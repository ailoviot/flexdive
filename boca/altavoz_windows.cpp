#include "altavoz.h"

#include <windows.h>
#include <mmsystem.h>

#include <cstring>
#include <list>
#include <utility>

static std::wstring a_utf16(const std::string &s) {
    if (s.empty()) return L"";
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), nullptr, 0);
    std::wstring w(static_cast<size_t>(n), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), static_cast<int>(s.size()), w.data(), n);
    return w;
}

// El número de waveOut de esa salida. Windows corta su nombre a 31 letras: basta con que empiece igual.
static UINT buscar_salida(const std::wstring &nombre) {
    if (nombre.empty()) return WAVE_MAPPER;
    const UINT n = waveOutGetNumDevs();
    for (UINT i = 0; i < n; ++i) {
        WAVEOUTCAPSW caps{};
        if (waveOutGetDevCapsW(i, &caps, sizeof(caps)) != MMSYSERR_NOERROR) continue;
        const std::wstring corto(caps.szPname);
        if (!corto.empty() && nombre.compare(0, corto.size(), corto) == 0) return i;
    }
    return WAVE_MAPPER;
}

struct Altavoz::Dentro {
    HWAVEOUT wo = nullptr;
    std::list<std::pair<WAVEHDR, std::vector<int16_t>>> trozos;
};

Altavoz::Altavoz() : d(std::make_unique<Dentro>()) {}
Altavoz::~Altavoz() { cerrar(); }

int Altavoz::numero(const std::string &salida) {
    const UINT n = buscar_salida(a_utf16(salida));
    return n == WAVE_MAPPER ? -1 : static_cast<int>(n);
}

bool Altavoz::abrir(const std::string &salida, int hz) {
    WAVEFORMATEX f{};
    f.wFormatTag = WAVE_FORMAT_PCM;
    f.nChannels = 1;
    f.nSamplesPerSec = static_cast<DWORD>(hz);
    f.wBitsPerSample = 16;
    f.nBlockAlign = 2;
    f.nAvgBytesPerSec = f.nSamplesPerSec * 2;
    const UINT dispositivo = buscar_salida(a_utf16(salida));
    if (dispositivo != WAVE_MAPPER && waveOutOpen(&d->wo, dispositivo, &f, 0, 0, CALLBACK_NULL) == MMSYSERR_NOERROR)
        return true;
    if (waveOutOpen(&d->wo, WAVE_MAPPER, &f, 0, 0, CALLBACK_NULL) == MMSYSERR_NOERROR) return true;
    d->wo = nullptr;
    return false;
}

bool Altavoz::abierto() const { return d->wo != nullptr; }

void Altavoz::tocar(const std::vector<int16_t> &muestras) {
    d->trozos.emplace_back();
    auto &t = d->trozos.back();
    t.second = muestras;
    std::memset(&t.first, 0, sizeof(WAVEHDR));
    t.first.lpData = reinterpret_cast<LPSTR>(t.second.data());
    t.first.dwBufferLength = static_cast<DWORD>(t.second.size() * 2);
    waveOutPrepareHeader(d->wo, &t.first, sizeof(WAVEHDR));
    waveOutWrite(d->wo, &t.first, sizeof(WAVEHDR));
}

void Altavoz::pausar(bool si) {
    if (!d->wo) return;
    if (si)
        waveOutPause(d->wo);
    else
        waveOutRestart(d->wo);
}

void Altavoz::callar() {
    if (d->wo) waveOutReset(d->wo);
}

bool Altavoz::sonando() const {
    for (auto &t : d->trozos)
        if (!(t.first.dwFlags & WHDR_DONE)) return true;
    return false;
}

void Altavoz::cerrar() {
    if (!d->wo) return;
    waveOutReset(d->wo);
    for (auto &t : d->trozos) waveOutUnprepareHeader(d->wo, &t.first, sizeof(WAVEHDR));
    d->trozos.clear();
    waveOutClose(d->wo);
    d->wo = nullptr;
}
