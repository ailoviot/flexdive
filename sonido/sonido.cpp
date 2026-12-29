#include "sonido.h"

#include <algorithm>
#include <atomic>
#include <chrono>
#include <condition_variable>
#include <deque>
#include <memory>
#include <mutex>
#include <new>
#include <string>

// Solo hace falta el dispositivo de sonido: fuera los decodificadores, el motor de mezclas y lo demás.
#define MA_NO_DECODING
#define MA_NO_ENCODING
#define MA_NO_ENGINE
#define MA_NO_NODE_GRAPH
#define MA_NO_RESOURCE_MANAGER
#define MA_NO_GENERATION
#define MINIAUDIO_IMPLEMENTATION
#include "miniaudio.h"

#ifdef __APPLE__
#include "mac.h"
#endif

namespace {

// Trozos cortos: se calla y se pausa sin que se note la demora.
constexpr ma_uint32 TROZO_MS = 10;
constexpr ma_uint32 TROZOS = 3;

struct Contexto {
    ma_context c;
    bool abierto = false;
    // Sin el «sonido nulo» de miniaudio: si no hay sonido de verdad, tiene que notarse.
    bool abrir() {
        static const ma_backend posibles[] = {ma_backend_coreaudio, ma_backend_pulseaudio, ma_backend_alsa};
        ma_context_config cfg = ma_context_config_init();
        cfg.pulse.pApplicationName = "flexDive";
        abierto = ma_context_init(posibles, 3, &cfg, &c) == MA_SUCCESS;
        return abierto;
    }
    ~Contexto() {
        if (abierto) ma_context_uninit(&c);
    }
};

bool buscar(ma_context *c, const char *nombre, ma_device_id *id) {
    if (!nombre || !*nombre) return false;
    ma_device_info *salidas = nullptr;
    ma_uint32 n = 0;
    if (ma_context_get_devices(c, &salidas, &n, nullptr, nullptr) != MA_SUCCESS) return false;
    for (ma_uint32 i = 0; i < n; ++i) {
        if (std::string(salidas[i].name) == nombre) {
            *id = salidas[i].id;
            return true;
        }
    }
    return false;
}

bool buscar_o_la_del_sistema(ma_context *c, const char *nombre, ma_device_id *id) {
    if (buscar(c, nombre, id)) return true;
    ma_device_info *salidas = nullptr;
    ma_uint32 n = 0;
    if (ma_context_get_devices(c, &salidas, &n, nullptr, nullptr) != MA_SUCCESS) return false;
    for (ma_uint32 i = 0; i < n; ++i) {
        if (salidas[i].isDefault) {
            *id = salidas[i].id;
            return true;
        }
    }
    return false;
}

}  // namespace

// El orden importa: al destruir se cierra primero el dispositivo (deja de llamar) y luego el contexto.
struct sonido_altavoz {
    Contexto contexto;
    ma_device d;
    bool abierto = false;
    std::mutex m;
    std::deque<int16_t> cola;
    bool pausa = false;
    // Lo que sigue en el dispositivo después de vaciarse la cola.
    ma_uint64 por_salir = 0;
    std::atomic<bool> parado{false};
    ~sonido_altavoz() {
        if (abierto) ma_device_uninit(&d);
    }
};

struct sonido_microfono {
    Contexto contexto;
    ma_device d;
    bool abierto = false;
    std::mutex m;
    std::condition_variable hay;
    std::deque<float> cola;
    size_t tope = 0;
    bool parado = false;
#ifdef __APPLE__
    // Para el eco, en vez de `d`.
    mac_eco *toma = nullptr;
    ma_data_converter a_hz;
    bool convierte = false;
#endif
    ~sonido_microfono() {
        if (abierto) ma_device_uninit(&d);
#ifdef __APPLE__
        if (toma) mac_eco_cerrar(toma);
        if (convierte) ma_data_converter_uninit(&a_hz, nullptr);
#endif
    }
};

static void sonar(ma_device *d, void *salida, const void *, ma_uint32 cuadros) {
    auto *a = static_cast<sonido_altavoz *>(d->pUserData);
    auto *s = static_cast<int16_t *>(salida);  // miniaudio lo entrega en silencio
    std::lock_guard<std::mutex> g(a->m);
    if (a->pausa) return;
    const size_t n = std::min<size_t>(cuadros, a->cola.size());
    std::copy_n(a->cola.begin(), n, s);
    a->cola.erase(a->cola.begin(), a->cola.begin() + static_cast<std::ptrdiff_t>(n));
    if (n > 0)
        a->por_salir = static_cast<ma_uint64>(d->sampleRate) * TROZO_MS * TROZOS / 1000;
    else
        a->por_salir -= std::min<ma_uint64>(a->por_salir, cuadros);
}

static void guardar(sonido_microfono *m, const float *e, ma_uint64 cuadros) {
    {
        std::lock_guard<std::mutex> g(m->m);
        m->cola.insert(m->cola.end(), e, e + cuadros);
        // Si nadie lee, se queda lo último.
        if (m->cola.size() > m->tope) m->cola.erase(m->cola.begin(), m->cola.end() - static_cast<std::ptrdiff_t>(m->tope));
    }
    m->hay.notify_one();
}

static void oir(ma_device *d, void *, const void *entrada, ma_uint32 cuadros) {
    guardar(static_cast<sonido_microfono *>(d->pUserData), static_cast<const float *>(entrada), cuadros);
}

#ifdef __APPLE__
static void oir_mac(void *dato, const float *muestras, uint32_t cuantas) {
    auto *m = static_cast<sonido_microfono *>(dato);
    float sale[1024];
    for (ma_uint64 i = 0; i < cuantas;) {
        ma_uint64 entran = cuantas - i, salen = 1024;
        if (ma_data_converter_process_pcm_frames(&m->a_hz, muestras + i, &entran, sale, &salen) != MA_SUCCESS || (entran == 0 && salen == 0)) return;
        guardar(m, sale, salen);
        i += entran;
    }
}
#endif

static void aviso_altavoz(const ma_device_notification *n) {
    if (n->type == ma_device_notification_type_stopped) static_cast<sonido_altavoz *>(n->pDevice->pUserData)->parado = true;
}

static void aviso_microfono(const ma_device_notification *n) {
    if (n->type != ma_device_notification_type_stopped) return;
    auto *m = static_cast<sonido_microfono *>(n->pDevice->pUserData);
    {
        std::lock_guard<std::mutex> g(m->m);
        m->parado = true;
    }
    m->hay.notify_one();
}

int32_t sonido_salidas(void (*ver)(void *, const char *, int32_t), void *dato) {
    Contexto c;
    ma_device_info *salidas = nullptr;
    ma_uint32 n = 0;
    if (!c.abrir() || ma_context_get_devices(&c.c, &salidas, &n, nullptr, nullptr) != MA_SUCCESS) return -1;
    for (ma_uint32 i = 0; i < n; ++i) ver(dato, salidas[i].name, salidas[i].isDefault ? 1 : 0);
    return static_cast<int32_t>(n);
}

sonido_altavoz *sonido_altavoz_abrir(const char *salida, uint32_t hz) try {
    auto a = std::make_unique<sonido_altavoz>();
    if (!a->contexto.abrir()) return nullptr;
    ma_device_id id;
    ma_device_config cfg = ma_device_config_init(ma_device_type_playback);
    cfg.playback.format = ma_format_s16;
    cfg.playback.channels = 1;
    cfg.sampleRate = hz;
    cfg.periodSizeInMilliseconds = TROZO_MS;
    cfg.periods = TROZOS;
    cfg.dataCallback = sonar;
    cfg.notificationCallback = aviso_altavoz;
    cfg.pUserData = a.get();
    cfg.pulse.pStreamNamePlayback = "Voz";
    // Se busca cada vez: si conectas o desconectas algo, la siguiente frase ya lo sabe.
    if (buscar(&a->contexto.c, salida, &id)) {
        cfg.playback.pDeviceID = &id;
        a->abierto = ma_device_init(&a->contexto.c, &cfg, &a->d) == MA_SUCCESS;
        cfg.playback.pDeviceID = nullptr;
    }
    if (!a->abierto) a->abierto = ma_device_init(&a->contexto.c, &cfg, &a->d) == MA_SUCCESS;
    if (!a->abierto || ma_device_start(&a->d) != MA_SUCCESS) return nullptr;
    return a.release();
} catch (...) {
    return nullptr;
}

void sonido_altavoz_tocar(sonido_altavoz *a, const int16_t *muestras, size_t cuantas) try {
    std::lock_guard<std::mutex> g(a->m);
    a->cola.insert(a->cola.end(), muestras, muestras + cuantas);
} catch (...) {
}

void sonido_altavoz_pausar(sonido_altavoz *a, int32_t si) {
    std::lock_guard<std::mutex> g(a->m);
    a->pausa = si != 0;
}

void sonido_altavoz_callar(sonido_altavoz *a) {
    std::lock_guard<std::mutex> g(a->m);
    a->cola.clear();
    a->por_salir = 0;
    a->pausa = false;
}

int32_t sonido_altavoz_sonando(sonido_altavoz *a) {
    // Si el dispositivo se paró solo, nadie va a vaciar la cola.
    if (a->parado) return 0;
    std::lock_guard<std::mutex> g(a->m);
    return !a->cola.empty() || a->por_salir > 0;
}

void sonido_altavoz_cerrar(sonido_altavoz *a) { delete a; }

// `eco`: en vez del micrófono, lo que suena por `salida`.
static sonido_microfono *abrir_captura(uint32_t hz, bool eco, const char *salida) try {
    auto m = std::make_unique<sonido_microfono>();
    if (!m->contexto.abrir()) return nullptr;
    m->tope = static_cast<size_t>(hz) * 5;
    ma_device_id id;
    ma_device_config cfg = ma_device_config_init(ma_device_type_capture);
    cfg.capture.format = ma_format_f32;
    cfg.capture.channels = 1;
    cfg.sampleRate = hz;
    cfg.periodSizeInMilliseconds = TROZO_MS;
    cfg.periods = TROZOS;
    cfg.dataCallback = oir;
    cfg.notificationCallback = aviso_microfono;
    cfg.pUserData = m.get();
    cfg.pulse.pStreamNameCapture = eco ? "Cancelar el eco" : "Micrófono";
    if (eco) {
        // Cada salida de PulseAudio (y del puente de PipeWire) tiene una entrada con su nombre y «.monitor».
        if (m->contexto.c.backend != ma_backend_pulseaudio || !buscar_o_la_del_sistema(&m->contexto.c, salida, &id)) return nullptr;
        const std::string monitor = std::string(id.pulse) + ".monitor";
        if (monitor.size() >= sizeof(id.pulse)) return nullptr;
        monitor.copy(id.pulse, monitor.size());
        id.pulse[monitor.size()] = '\0';
        cfg.capture.pDeviceID = &id;
    }
    m->abierto = ma_device_init(&m->contexto.c, &cfg, &m->d) == MA_SUCCESS;
    if (!m->abierto || ma_device_start(&m->d) != MA_SUCCESS) return nullptr;
    return m.release();
} catch (...) {
    return nullptr;
}

sonido_microfono *sonido_microfono_abrir(uint32_t hz) { return abrir_captura(hz, false, nullptr); }

#ifdef __APPLE__
sonido_microfono *sonido_eco_abrir(const char *, uint32_t hz) try {
    auto m = std::make_unique<sonido_microfono>();
    m->tope = static_cast<size_t>(hz) * 5;
    uint32_t suyos = 0;
    m->toma = mac_eco_abrir(&suyos);
    if (!m->toma) return nullptr;
    const auto cfg = ma_data_converter_config_init(ma_format_f32, ma_format_f32, 1, 1, suyos, hz);
    m->convierte = ma_data_converter_init(&cfg, nullptr, &m->a_hz) == MA_SUCCESS;
    if (!m->convierte || !mac_eco_empezar(m->toma, oir_mac, m.get())) return nullptr;
    return m.release();
} catch (...) {
    return nullptr;
}
#else
sonido_microfono *sonido_eco_abrir(const char *salida, uint32_t hz) { return abrir_captura(hz, true, salida); }
#endif

int32_t sonido_microfono_leer(sonido_microfono *m, float *muestras, int32_t caben, int32_t espera_ms) {
    std::unique_lock<std::mutex> g(m->m);
    m->hay.wait_for(g, std::chrono::milliseconds(espera_ms), [&] { return m->parado || !m->cola.empty(); });
    const auto n = std::min<std::ptrdiff_t>(std::max(0, caben), static_cast<std::ptrdiff_t>(m->cola.size()));
    if (n == 0) return m->parado ? -1 : 0;
    std::copy_n(m->cola.begin(), n, muestras);
    m->cola.erase(m->cola.begin(), m->cola.begin() + n);
    return static_cast<int32_t>(n);
}

void sonido_microfono_cerrar(sonido_microfono *m) { delete m; }
