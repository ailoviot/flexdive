// oido.exe: el oído de flexDive. Carga un modelo de Whisper una sola vez y transcribe, en tu PC y sin internet,
// cada frase que le pase flexDive por la entrada estándar.
//
// Uso: oido.exe <modelo.bin> <idioma> <hilos>
// Protocolo (binario, little-endian), repetido por cada frase:
//   entrada: u32 n, n muestras f32 (16 kHz, mono), u32 m, m bytes UTF-8 de pista (vocabulario; puede ser 0)
//   salida:  una línea «TEXTO\t<prob. de que no sea voz>\t<ms>\t<confianza 0-1>\t<texto>»
// Al arrancar escribe «LISTO» o «ERROR\t<motivo>». Termina cuando se cierra la entrada.
//
// Modo detector de voz: oido.exe --vad <modelo-silero.bin>
//   entrada: u32 n y n muestras f32 (múltiplo de 512 = 32 ms); n = 0 reinicia el estado (nueva escucha)
//   salida:  n/512 probabilidades f32 (0-1) de que cada tramo sea voz humana, en binario

#include "whisper.h"

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

#if defined(__x86_64__) || defined(_M_X64)
#include <xmmintrin.h>
#endif
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

static bool leer(void * destino, size_t bytes) {
    return bytes == 0 || std::fread(destino, 1, bytes, stdin) == bytes;
}

// Silero (red neuronal pequeña): distingue la voz de golpes, ropa, música o ventiladores. El estado sigue de un
// tramo al siguiente, como en una escucha continua.
static int detector(const char * modelo) {
#if defined(__x86_64__) || defined(_M_X64)
    // En silencio la red da números diminutos, muy lentos en los procesadores Intel: cuentan como cero.
    _mm_setcsr(_mm_getcsr() | _MM_FLUSH_ZERO_ON);
#endif
#ifdef _WIN32
    _setmode(_fileno(stdout), _O_BINARY);
#endif
    whisper_vad_context_params p = whisper_vad_default_context_params();
    p.n_threads = 1;
    p.use_gpu = false;
    whisper_vad_context * vad = whisper_vad_init_from_file_with_params(modelo, p);
    if (vad == nullptr) {
        std::printf("ERROR\tno pude cargar el detector %s\n", modelo);
        std::fflush(stdout);
        return 1;
    }
    std::printf("LISTO\n");
    std::fflush(stdout);
    std::vector<float> audio;
    bool reiniciar = true;
    while (true) {
        uint32_t n = 0;
        if (!leer(&n, 4)) break;
        if (n == 0) {
            reiniciar = true;
            continue;
        }
        audio.resize(n);
        if (!leer(audio.data(), size_t(n) * 4)) break;
        if (!whisper_vad_detect_speech_continuo(vad, audio.data(), int(n), reiniciar)) break;
        reiniciar = false;
        const int k = whisper_vad_n_probs(vad);
        std::fwrite(whisper_vad_probs(vad), sizeof(float), size_t(k), stdout);
        std::fflush(stdout);
    }
    whisper_vad_free(vad);
    return 0;
}

int main(int argc, char ** argv) {
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
#endif
    whisper_log_set([](enum ggml_log_level, const char *, void *) {}, nullptr);
    if (argc >= 3 && std::string(argv[1]) == "--vad") {
        return detector(argv[2]);
    }
    if (argc < 4) {
        std::printf("ERROR\tuso: oido <modelo> <idioma> <hilos>\n");
        return 2;
    }
#ifdef _WIN32
    _setmode(_fileno(stdin), _O_BINARY);
#endif
    // Sin mensajes de whisper.cpp en la salida: solo nuestro protocolo.
    whisper_log_set([](enum ggml_log_level, const char *, void *) {}, nullptr);

    whisper_context_params cparams = whisper_context_default_params();
    cparams.use_gpu = false;
    whisper_context * ctx = whisper_init_from_file_with_params(argv[1], cparams);
    if (ctx == nullptr) {
        std::printf("ERROR\tno pude cargar el modelo %s\n", argv[1]);
        std::fflush(stdout);
        return 1;
    }
    const std::string idioma = argv[2];
    const int hilos = std::max(1, std::atoi(argv[3]));
    std::printf("LISTO\n");
    std::fflush(stdout);

    std::vector<float> audio;
    std::string pista;
    // Un estado propio: whisper.cpp guarda el codificador de la frase anterior, y si la nueva es más corta (menos
    // contexto de audio) la decodificaba mal: tras una orden larga, la siguiente corta salía repetida o cambiada
    // («Necesito que abras Paint. Necesito que abras Paint…»; medido el 21-12). Cuando el contexto baja, estado nuevo.
    whisper_state * estado = nullptr;
    int ctx_anterior = 0;
    while (true) {
        uint32_t n = 0;
        if (!leer(&n, 4)) break;
        audio.resize(n);
        if (!leer(audio.data(), size_t(n) * 4)) break;
        uint32_t m = 0;
        if (!leer(&m, 4)) break;
        pista.assign(m, '\0');
        if (!leer(pista.data(), m)) break;

        const auto inicio = std::chrono::steady_clock::now();
        // Pruebas: OIDO_HAZ=n usa búsqueda en haz; OIDO_CTX=0 usa la ventana completa de 30 s.
        static const int haz = std::getenv("OIDO_HAZ") ? std::atoi(std::getenv("OIDO_HAZ")) : 0;
        static const bool ctx_completo = std::getenv("OIDO_CTX") && std::string(std::getenv("OIDO_CTX")) == "0";
        whisper_full_params p = whisper_full_default_params(haz > 1 ? WHISPER_SAMPLING_BEAM_SEARCH : WHISPER_SAMPLING_GREEDY);
        if (haz > 1) p.beam_search.beam_size = haz;
        p.language = idioma.c_str();
        p.n_threads = hilos;
        p.translate = false;
        p.no_context = true;
        p.no_timestamps = true;
        p.single_segment = true;
        p.suppress_blank = true;
        p.print_progress = false;
        p.print_realtime = false;
        p.print_timestamps = false;
        p.print_special = false;
        p.initial_prompt = pista.empty() ? nullptr : pista.c_str();
        // Frases cortas: el codificador solo mira el audio que hay (más el margen), no 30 s.
        const float segundos = float(n) / 16000.0f;
        p.audio_ctx = ctx_completo ? 0 : std::min(1500, int(segundos / 30.0f * 1500.0f) + 128);
        // Sin reintentos a más temperatura y con tope de palabras: a veces se atascaba repitiendo la frase
        // («Necesito que abras Paint. Necesito que abras Paint.») y tardaba 8-15 s en vez de 1 s (medido el 21-12).
        // Una orden dicha trae a lo sumo ~4 palabras (≈ 6 tokens) por segundo.
        static const bool reintentos = std::getenv("OIDO_REINTENTOS") && std::string(std::getenv("OIDO_REINTENTOS")) == "1";
        if (!reintentos) p.temperature_inc = 0.0f;
        p.max_tokens = std::min(224, 16 + int(segundos * 8.0f));
        if (estado == nullptr || p.audio_ctx < ctx_anterior || p.audio_ctx == 0) {
            if (estado != nullptr) whisper_free_state(estado);
            estado = whisper_init_state(ctx);
        }
        ctx_anterior = p.audio_ctx == 0 ? 1500 : p.audio_ctx;

        std::string texto;
        float sin_voz = 1.0f;
        // Confianza: la probabilidad media de las palabras (tokens de texto) que eligió.
        double suma_p = 0.0;
        int tokens = 0;
        if (estado != nullptr && n > 1600 && whisper_full_with_state(ctx, estado, p, audio.data(), int(n)) == 0) {
            sin_voz = 0.0f;
            const whisper_token fin = whisper_token_eot(ctx);
            const int segmentos = whisper_full_n_segments_from_state(estado);
            for (int i = 0; i < segmentos; ++i) {
                texto += whisper_full_get_segment_text_from_state(estado, i);
                sin_voz = std::max(sin_voz, whisper_full_get_segment_no_speech_prob_from_state(estado, i));
                for (int j = 0; j < whisper_full_n_tokens_from_state(estado, i); ++j) {
                    if (whisper_full_get_token_id_from_state(estado, i, j) >= fin) continue;
                    suma_p += whisper_full_get_token_p_from_state(estado, i, j);
                    ++tokens;
                }
            }
        }
        const double confianza = tokens > 0 ? suma_p / tokens : 0.0;
        std::replace(texto.begin(), texto.end(), '\n', ' ');
        std::replace(texto.begin(), texto.end(), '\t', ' ');
        const auto ms = std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - inicio).count();
        std::printf("TEXTO\t%.3f\t%lld\t%.3f\t%s\n", sin_voz, static_cast<long long>(ms), confianza, texto.c_str());
        std::fflush(stdout);
    }
    if (estado != nullptr) whisper_free_state(estado);
    whisper_free(ctx);
    return 0;
}
