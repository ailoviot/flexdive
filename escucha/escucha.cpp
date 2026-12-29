// escucha.exe: el oído rápido de flexDive en CPU (sherpa-onnx, el mismo motor de la voz). Carga un modelo una vez y
// transcribe cada frase que le pase flexDive, en tu PC y sin internet. Habla el mismo protocolo que oido.exe
// (Whisper), así flexDive usa uno u otro sin cambiar nada más.
//
// Uso: escucha.exe <carpeta del modelo> <idioma> <hilos>
//   La carpeta decide el modelo por lo que contiene:
//   - model.int8.onnx + tokens.txt (carpeta «omnilingual…»): Omnilingual ASR CTC de Meta, 1600 idiomas;
//   - model.int8.onnx + tokens.txt (carpeta «sense…»): SenseVoice (zh, en, ja, ko, yue);
//   - encoder/decoder/joiner.int8.onnx + tokens.txt: transductor NeMo (Parakeet).
// Protocolo (binario, little-endian), repetido por cada frase:
//   entrada: u32 n, n muestras f32 (16 kHz, mono), u32 m, m bytes UTF-8 de pista (aquí no se usa)
//   salida:  una línea «TEXTO\t<prob. de que no sea voz>\t<ms>\t<confianza 0-1>\t<texto>»
//
// Uso: escucha.exe --huella <modelo.onnx> <hilos>
//   Quién habla, sea cual sea el idioma: la misma entrada, y por cada frase una línea
//   «HUELLA\t<ms>\t<números separados por espacios>» (vector de norma 1; vacío si el audio es demasiado corto).
// Al arrancar escribe «LISTO» o «ERROR\t<motivo>». Termina cuando se cierra la entrada.

#include "c-api.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <string>
#include <vector>

#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
#endif

namespace fs = std::filesystem;

static bool leer(void * destino, size_t bytes) {
    return bytes == 0 || std::fread(destino, 1, bytes, stdin) == bytes;
}

static std::string minusculas(std::string s) {
    std::transform(s.begin(), s.end(), s.begin(), [](unsigned char c) { return char(std::tolower(c)); });
    return s;
}

// Lee una petición (audio y pista). Falso cuando se cierra la entrada.
static bool leer_peticion(std::vector<float> & audio, std::string & pista) {
    uint32_t n = 0, m = 0;
    if (!leer(&n, 4)) return false;
    audio.resize(n);
    if (!leer(audio.data(), size_t(n) * 4) || !leer(&m, 4)) return false;
    pista.assign(m, '\0');
    return leer(pista.data(), m);
}

static long long ms_desde(std::chrono::steady_clock::time_point inicio) {
    return std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::steady_clock::now() - inicio).count();
}

// La huella de la voz de cada frase.
static int huellas(const char * modelo, int hilos) {
    SherpaOnnxSpeakerEmbeddingExtractorConfig c;
    std::memset(&c, 0, sizeof(c));
    c.model = modelo;
    c.num_threads = hilos;
    c.provider = "cpu";
    const auto * extractor = SherpaOnnxCreateSpeakerEmbeddingExtractor(&c);
    if (extractor == nullptr) {
        std::printf("ERROR\tno pude cargar el modelo %s (huella)\n", modelo);
        std::fflush(stdout);
        return 1;
    }
    const int dimension = SherpaOnnxSpeakerEmbeddingExtractorDim(extractor);
    std::printf("LISTO\n");
    std::fflush(stdout);
    std::vector<float> audio;
    std::string pista;
    while (leer_peticion(audio, pista)) {
        const auto inicio = std::chrono::steady_clock::now();
        const auto * s = SherpaOnnxSpeakerEmbeddingExtractorCreateStream(extractor);
        SherpaOnnxOnlineStreamAcceptWaveform(s, 16000, audio.data(), int32_t(audio.size()));
        SherpaOnnxOnlineStreamInputFinished(s);
        std::string numeros;
        if (audio.size() >= 8000 && SherpaOnnxSpeakerEmbeddingExtractorIsReady(extractor, s)) {
            if (const float * v = SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(extractor, s)) {
                double suma = 0.0;
                for (int i = 0; i < dimension; ++i) suma += double(v[i]) * v[i];
                const double norma = std::sqrt(suma);
                char b[24];
                for (int i = 0; norma > 0.0 && i < dimension; ++i) {
                    std::snprintf(b, sizeof(b), i ? " %.5f" : "%.5f", v[i] / norma);
                    numeros += b;
                }
                SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(v);
            }
        }
        SherpaOnnxDestroyOnlineStream(s);
        std::printf("HUELLA\t%lld\t%s\n", ms_desde(inicio), numeros.c_str());
        std::fflush(stdout);
    }
    SherpaOnnxDestroySpeakerEmbeddingExtractor(extractor);
    return 0;
}

int main(int argc, char ** argv) {
#ifdef _WIN32
    // Las muestras llegan en binario: sin esto Windows corta la entrada en el primer byte 0x1A.
    _setmode(_fileno(stdin), _O_BINARY);
#endif
    if (argc < 4) {
        std::printf("ERROR\tuso: escucha <carpeta del modelo> <idioma> <hilos>\n");
        return 1;
    }
    if (std::string(argv[1]) == "--huella") {
        return huellas(argv[2], std::max(1, std::atoi(argv[3])));
    }
    const fs::path carpeta = fs::u8path(argv[1]);
    const std::string idioma = argv[2];
    const int hilos = std::max(1, std::atoi(argv[3]));
    const std::string nombre = minusculas(carpeta.filename().u8string());
    auto ruta = [&](const char * archivo) { return (carpeta / archivo).u8string(); };

    const std::string tokens = ruta("tokens.txt");
    const std::string modelo = ruta("model.int8.onnx");
    const std::string encoder = ruta("encoder.int8.onnx");
    const std::string decoder = ruta("decoder.int8.onnx");
    const std::string joiner = ruta("joiner.int8.onnx");

    SherpaOnnxOfflineRecognizerConfig c;
    std::memset(&c, 0, sizeof(c));
    c.feat_config.sample_rate = 16000;
    c.feat_config.feature_dim = 80;
    c.model_config.tokens = tokens.c_str();
    c.model_config.num_threads = hilos;
    c.model_config.provider = "cpu";
    c.decoding_method = "greedy_search";

    std::string tipo;
    if (fs::exists(fs::u8path(encoder)) && fs::exists(fs::u8path(joiner))) {
        tipo = "parakeet";
        c.model_config.transducer.encoder = encoder.c_str();
        c.model_config.transducer.decoder = decoder.c_str();
        c.model_config.transducer.joiner = joiner.c_str();
        c.model_config.model_type = "nemo_transducer";
    } else if (nombre.find("sense") != std::string::npos) {
        tipo = "sensevoice";
        c.model_config.sense_voice.model = modelo.c_str();
        c.model_config.sense_voice.language = idioma.c_str();
        c.model_config.sense_voice.use_itn = 1;
    } else {
        tipo = "omnilingual";
        c.model_config.omnilingual.model = modelo.c_str();
    }

    const SherpaOnnxOfflineRecognizer * reconocedor = SherpaOnnxCreateOfflineRecognizer(&c);
    if (reconocedor == nullptr) {
        std::printf("ERROR\tno pude cargar el modelo %s (%s)\n", argv[1], tipo.c_str());
        std::fflush(stdout);
        return 1;
    }
    std::printf("LISTO\n");
    std::fflush(stdout);

    std::vector<float> audio;
    std::string pista;
    while (leer_peticion(audio, pista)) {
        const size_t n = audio.size();
        const auto inicio = std::chrono::steady_clock::now();
        std::string texto;
        double confianza = 0.0;
        if (n > 1600) {
            const SherpaOnnxOfflineStream * s = SherpaOnnxCreateOfflineStream(reconocedor);
            SherpaOnnxAcceptWaveformOffline(s, 16000, audio.data(), int32_t(n));
            SherpaOnnxDecodeOfflineStream(reconocedor, s);
            const SherpaOnnxOfflineRecognizerResult * r = SherpaOnnxGetOfflineStreamResult(s);
            if (r != nullptr) {
                if (r->text != nullptr) texto = r->text;
                // Confianza: la probabilidad media de los tokens elegidos (si el modelo la da).
                if (r->ys_log_probs != nullptr && r->count > 0) {
                    double suma = 0.0;
                    for (int i = 0; i < r->count; ++i) suma += std::exp(double(r->ys_log_probs[i]));
                    confianza = suma / r->count;
                } else if (!texto.empty()) {
                    confianza = 0.9;
                }
                SherpaOnnxDestroyOfflineRecognizerResult(r);
            }
            SherpaOnnxDestroyOfflineStream(s);
        }
        // Sin espacios de sobra ni saltos de línea (el protocolo es una línea por frase).
        std::replace(texto.begin(), texto.end(), '\n', ' ');
        std::replace(texto.begin(), texto.end(), '\t', ' ');
        const auto a = texto.find_first_not_of(' ');
        texto = a == std::string::npos ? std::string() : texto.substr(a, texto.find_last_not_of(' ') - a + 1);
        const float sin_voz = texto.empty() ? 1.0f : 0.0f;
        const long long ms = ms_desde(inicio);
        std::printf("TEXTO\t%.3f\t%lld\t%.3f\t%s\n", sin_voz, ms, confianza, texto.c_str());
        std::fflush(stdout);
    }
    SherpaOnnxDestroyOfflineRecognizer(reconocedor);
    return 0;
}
