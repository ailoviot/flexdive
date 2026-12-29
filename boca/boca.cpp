// boca: la voz natural de flexDive (Supertonic 3 con sherpa-onnx). Todo en el PC, sin internet.
// Uso: boca <carpeta del modelo> <hilos>
//
// Órdenes por la entrada estándar (una por línea, UTF-8, campos separados por tabulador):
//   DECIR\t<id>\t<idioma>\t<voz>\t<velocidad>\t<pasos>\t<texto>
//       La dice frase a frase: suena la primera mientras prepara la siguiente.
//   CALLAR
//       Se calla al instante y olvida lo pendiente.
//   PAUSA / SIGUE
//       Deja la voz en suspenso donde va (alguien empezó a hablar: ¿es para ella?) y la retoma desde ahí.
//       CALLAR y SIGUE quitan la pausa; lo que se diga mientras tanto espera.
//   ARCHIVO\t<ruta.wav>\t<idioma>\t<voz>\t<velocidad>\t<pasos>\t<texto>
//       La guarda en un WAV en vez de sonarla (para pruebas).
//   SALIDA\t<nombre del dispositivo>
//       Suena por esa salida («Altavoces (Realtek(R) Audio)»); vacío = la del sistema. Si esa salida
//       desaparece (se desconecta), vuelve a la del sistema.
// Respuestas por la salida estándar:
//   LISTO\t<hz>\t<voces>
//   EMPIEZA\t<id>\t<ms desde la orden hasta el primer sonido>
//   TERMINO\t<id>          terminó de sonar
//   CORTADO\t<id>          se calló a mitad
//   ARCHIVO\t<ms total>\t<ms de la primera frase>\t<segundos de audio>
//   SALIDA\t<número de la salida o -1 si es la del sistema>
//   ERROR\t<motivo>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

#include <algorithm>
#include <atomic>
#include <chrono>
#include <cmath>
#include <condition_variable>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <iostream>
#include <mutex>
#include <string>
#include <thread>
#include <utility>
#include <vector>

#include "altavoz.h"
#include "c-api.h"

using Reloj = std::chrono::steady_clock;

static std::mutex salida_mtx;
static void responder(const std::string &s) {
    std::lock_guard<std::mutex> g(salida_mtx);
    std::fwrite(s.data(), 1, s.size(), stdout);
    std::fputc('\n', stdout);
    std::fflush(stdout);
}

static long long ms_desde(Reloj::time_point t) {
    return std::chrono::duration_cast<std::chrono::milliseconds>(Reloj::now() - t).count();
}

static std::string recortar(const std::string &s) {
    size_t a = s.find_first_not_of(" \t\r\n");
    if (a == std::string::npos) return "";
    size_t b = s.find_last_not_of(" \t\r\n");
    return s.substr(a, b - a + 1);
}

static std::vector<std::string> campos(const std::string &linea, size_t cuantos) {
    // Los primeros `cuantos - 1` campos van separados por tabulador; el último es el resto (el texto).
    std::vector<std::string> v;
    size_t i = 0;
    while (v.size() + 1 < cuantos) {
        size_t j = linea.find('\t', i);
        if (j == std::string::npos) break;
        v.push_back(linea.substr(i, j - i));
        i = j + 1;
    }
    v.push_back(linea.substr(std::min(i, linea.size())));
    return v;
}

// Frases: se corta tras . ! ? ; : … seguidos de un espacio (o al final). «3.5» no se corta.
// Los trozos muy cortos («1.», «Sí.») van con la siguiente frase.
static std::vector<std::string> frases(const std::string &texto) {
    std::vector<std::string> crudas;
    std::string actual;
    for (size_t i = 0; i < texto.size(); ++i) {
        const unsigned char c = static_cast<unsigned char>(texto[i]);
        actual += texto[i];
        bool fin = c == '.' || c == '!' || c == '?' || c == ';' || c == ':';
        if (!fin && c == 0xA6 && i >= 2 && static_cast<unsigned char>(texto[i - 1]) == 0x80 &&
            static_cast<unsigned char>(texto[i - 2]) == 0xE2) {
            fin = true;  // «…»
        }
        if (fin && (i + 1 == texto.size() || texto[i + 1] == ' ')) {
            std::string f = recortar(actual);
            if (!f.empty()) crudas.push_back(f);
            actual.clear();
        }
    }
    std::string f = recortar(actual);
    if (!f.empty()) crudas.push_back(f);

    std::vector<std::string> salida;
    std::string pendiente;
    for (auto &c : crudas) {
        pendiente = pendiente.empty() ? c : pendiente + " " + c;
        if (pendiente.size() >= 4) {
            salida.push_back(pendiente);
            pendiente.clear();
        }
    }
    if (!pendiente.empty()) {
        if (salida.empty()) salida.push_back(pendiente);
        else salida.back() += " " + pendiente;
    }
    return salida;
}

struct Pedido {
    bool archivo = false;
    std::string id;  // o la ruta del WAV
    std::string idioma = "es";
    int voz = 0;
    float velocidad = 1.0f;
    int pasos = 5;
    std::string texto;
    Reloj::time_point llegada = Reloj::now();
};

static const SherpaOnnxOfflineTts *tts = nullptr;
static std::mutex cola_mtx;
static std::condition_variable cola_cv;
static std::deque<Pedido> cola;
// Cada CALLAR la cambia: lo que se estaba generando o sonando con otra época se abandona.
static std::atomic<unsigned long long> epoca{0};

// La salida elegida; vacía = la del sistema.
static std::mutex elegida_mtx;
static std::string salida_elegida;

static std::mutex altavoz_mtx;
static Altavoz *altavoz_actual = nullptr;
// En pausa (PAUSA): el altavoz que se abra mientras tanto también empieza en pausa.
static bool en_pausa = false;

struct Contexto {
    unsigned long long mia;
};

static int32_t seguir(const float *, int32_t, float, void *arg) {
    return epoca.load() == static_cast<Contexto *>(arg)->mia ? 1 : 0;
}

// Una frase en muestras de 16 bits, con un respiro de `silencio_ms` al final.
static std::vector<int16_t> generar(const Pedido &p, const std::string &frase, Contexto *ctx, int *hz) {
    std::string extra = "{\"lang\":\"" + p.idioma + "\",\"silence_duration\":0.1}";
    SherpaOnnxGenerationConfig cfg;
    std::memset(&cfg, 0, sizeof(cfg));
    cfg.sid = p.voz;
    cfg.speed = p.velocidad;
    cfg.num_steps = p.pasos;
    cfg.silence_scale = 0.2f;
    cfg.extra = extra.c_str();
    const SherpaOnnxGeneratedAudio *a = SherpaOnnxOfflineTtsGenerateWithConfig(tts, frase.c_str(), &cfg, seguir, ctx);
    std::vector<int16_t> salida;
    if (!a) return salida;
    *hz = a->sample_rate;
    const int silencio = a->sample_rate * 160 / 1000;
    salida.reserve(static_cast<size_t>(a->n) + silencio);
    // Sale bajita (≈ -26 dB de media): se sube un poco, sin pasar de 0,95 en el pico.
    float pico = 0.0f;
    for (int32_t i = 0; i < a->n; ++i) pico = std::max(pico, std::fabs(a->samples[i]));
    const float ganancia = pico > 0.0f ? std::min(1.8f, 0.95f / pico) : 1.0f;
    for (int32_t i = 0; i < a->n; ++i) {
        float m = std::max(-1.0f, std::min(1.0f, a->samples[i] * ganancia));
        salida.push_back(static_cast<int16_t>(std::lround(m * 32767.0f)));
    }
    salida.insert(salida.end(), static_cast<size_t>(silencio), 0);
    SherpaOnnxDestroyOfflineTtsGeneratedAudio(a);
    return salida;
}

static void escribir_wav(const std::string &ruta, const std::vector<int16_t> &m, int hz) {
    FILE *f = std::fopen(ruta.c_str(), "wb");
    if (!f) return;
    const uint32_t datos = static_cast<uint32_t>(m.size() * 2);
    const uint32_t riff = 36 + datos;
    const uint16_t pcm = 1, canales = 1, bits = 16, bloque = 2;
    const uint32_t ritmo = static_cast<uint32_t>(hz) * 2, frecuencia = static_cast<uint32_t>(hz), fmt = 16;
    std::fwrite("RIFF", 1, 4, f);
    std::fwrite(&riff, 4, 1, f);
    std::fwrite("WAVEfmt ", 1, 8, f);
    std::fwrite(&fmt, 4, 1, f);
    std::fwrite(&pcm, 2, 1, f);
    std::fwrite(&canales, 2, 1, f);
    std::fwrite(&frecuencia, 4, 1, f);
    std::fwrite(&ritmo, 4, 1, f);
    std::fwrite(&bloque, 2, 1, f);
    std::fwrite(&bits, 2, 1, f);
    std::fwrite("data", 1, 4, f);
    std::fwrite(&datos, 4, 1, f);
    std::fwrite(m.data(), 2, m.size(), f);
    std::fclose(f);
}

static void trabajar() {
    while (true) {
        Pedido p;
        Contexto ctx{};
        {
            std::unique_lock<std::mutex> g(cola_mtx);
            cola_cv.wait(g, [] { return !cola.empty(); });
            p = std::move(cola.front());
            cola.pop_front();
            ctx.mia = epoca.load();
        }
        const auto partes = frases(p.texto);
        int hz = SherpaOnnxOfflineTtsSampleRate(tts);

        if (p.archivo) {
            std::vector<int16_t> todo;
            long long primera = -1;
            for (auto &f : partes) {
                auto m = generar(p, f, &ctx, &hz);
                if (primera < 0) primera = ms_desde(p.llegada);
                todo.insert(todo.end(), m.begin(), m.end());
            }
            escribir_wav(p.id, todo, hz);
            char linea[160];
            std::snprintf(linea, sizeof(linea), "ARCHIVO\t%lld\t%lld\t%.2f", ms_desde(p.llegada), primera,
                          double(todo.size()) / double(hz));
            responder(linea);
            continue;
        }

        Altavoz a;
        bool abierto = false, empezo = false, cortado = false;
        for (auto &f : partes) {
            if (epoca.load() != ctx.mia) {
                cortado = true;
                break;
            }
            auto m = generar(p, f, &ctx, &hz);
            if (epoca.load() != ctx.mia) {
                cortado = true;
                break;
            }
            if (m.empty()) continue;
            {
                std::lock_guard<std::mutex> g(altavoz_mtx);
                if (!abierto) {
                    // Se busca en cada frase: si conectas o desconectas algo, la siguiente ya lo sabe.
                    std::string salida;
                    {
                        std::lock_guard<std::mutex> e(elegida_mtx);
                        salida = salida_elegida;
                    }
                    abierto = a.abrir(salida, hz);
                    if (!abierto) {
                        responder("ERROR\tno pude abrir el altavoz");
                        break;
                    }
                    altavoz_actual = &a;
                    if (en_pausa) a.pausar(true);
                }
                a.tocar(m);
            }
            if (!empezo) {
                empezo = true;
                responder("EMPIEZA\t" + p.id + "\t" + std::to_string(ms_desde(p.llegada)));
            }
        }
        while (abierto && !cortado) {
            if (epoca.load() != ctx.mia) {
                cortado = true;
                break;
            }
            {
                std::lock_guard<std::mutex> g(altavoz_mtx);
                if (!a.sonando()) break;
            }
            std::this_thread::sleep_for(std::chrono::milliseconds(15));
        }
        {
            std::lock_guard<std::mutex> g(altavoz_mtx);
            a.cerrar();
            altavoz_actual = nullptr;
        }
        responder((cortado ? "CORTADO\t" : "TERMINO\t") + p.id);
    }
}

static bool leer_pedido(const std::string &linea, bool archivo, Pedido *p) {
    auto c = campos(linea, 7);
    if (c.size() < 7) return false;
    p->archivo = archivo;
    p->id = c[1];
    p->idioma = c[2].empty() ? "es" : c[2];
    p->voz = std::atoi(c[3].c_str());
    p->velocidad = static_cast<float>(std::atof(c[4].c_str()));
    if (!(p->velocidad > 0.3f && p->velocidad < 3.0f)) p->velocidad = 1.0f;
    p->pasos = std::max(1, std::min(32, std::atoi(c[5].c_str())));
    p->texto = c[6];
    p->llegada = Reloj::now();
    return true;
}

int main(int argc, char **argv) {
    if (argc < 3) {
        responder("ERROR\tuso: boca <carpeta del modelo> <hilos>");
        return 2;
    }
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
    const char barra = '\\';
#else
    const char barra = '/';
#endif
    const std::string carpeta = argv[1];
    const int hilos = std::max(1, std::atoi(argv[2]));
    auto ruta = [&](const char *archivo) { return carpeta + barra + archivo; };
    const std::string dp = ruta("duration_predictor.int8.onnx"), te = ruta("text_encoder.int8.onnx"),
                      ve = ruta("vector_estimator.int8.onnx"), vo = ruta("vocoder.int8.onnx"), js = ruta("tts.json"),
                      ui = ruta("unicode_indexer.bin"), vs = ruta("voice.bin");

    SherpaOnnxOfflineTtsConfig config;
    std::memset(&config, 0, sizeof(config));
    config.model.supertonic.duration_predictor = dp.c_str();
    config.model.supertonic.text_encoder = te.c_str();
    config.model.supertonic.vector_estimator = ve.c_str();
    config.model.supertonic.vocoder = vo.c_str();
    config.model.supertonic.tts_json = js.c_str();
    config.model.supertonic.unicode_indexer = ui.c_str();
    config.model.supertonic.voice_style = vs.c_str();
    config.model.num_threads = hilos;
    config.model.provider = "cpu";
    config.max_num_sentences = 1;
    config.silence_scale = 0.2f;
    tts = SherpaOnnxCreateOfflineTts(&config);
    if (!tts) {
        responder("ERROR\tno pude cargar la voz de " + carpeta);
        return 1;
    }
    responder("LISTO\t" + std::to_string(SherpaOnnxOfflineTtsSampleRate(tts)) + "\t" +
              std::to_string(SherpaOnnxOfflineTtsNumSpeakers(tts)));

    std::thread(trabajar).detach();

    std::string linea;
    while (std::getline(std::cin, linea)) {
        if (!linea.empty() && linea.back() == '\r') linea.pop_back();
        if (linea == "CALLAR") {
            {
                std::lock_guard<std::mutex> g(cola_mtx);
                cola.clear();
            }
            epoca.fetch_add(1);
            std::lock_guard<std::mutex> g(altavoz_mtx);
            en_pausa = false;
            if (altavoz_actual) altavoz_actual->callar();
            continue;
        }
        if (linea == "PAUSA" || linea == "SIGUE") {
            std::lock_guard<std::mutex> g(altavoz_mtx);
            en_pausa = linea == "PAUSA";
            if (altavoz_actual) altavoz_actual->pausar(en_pausa);
            continue;
        }
        if (linea.rfind("SALIDA\t", 0) == 0 || linea == "SALIDA") {
            const std::string nombre = recortar(linea.size() > 7 ? linea.substr(7) : "");
            {
                std::lock_guard<std::mutex> g(elegida_mtx);
                salida_elegida = nombre;
            }
            responder("SALIDA\t" + std::to_string(Altavoz::numero(nombre)));
            continue;
        }
        Pedido p;
        const bool archivo = linea.rfind("ARCHIVO\t", 0) == 0;
        if ((archivo || linea.rfind("DECIR\t", 0) == 0) && leer_pedido(linea, archivo, &p)) {
            std::lock_guard<std::mutex> g(cola_mtx);
            cola.push_back(std::move(p));
            cola_cv.notify_one();
        } else if (!linea.empty()) {
            responder("ERROR\torden desconocida");
        }
    }
    // Se cerró la entrada: flexDive se fue. Se calla y termina.
    epoca.fetch_add(1);
    {
        std::lock_guard<std::mutex> g(altavoz_mtx);
        if (altavoz_actual) altavoz_actual->callar();
    }
    // Sin esperar al hilo que habla: en Linux, cerrar con él en marcha se queda colgado.
    std::_Exit(0);
}
