#include "altavoz.h"

#include "../sonido/sonido.h"

struct Altavoz::Dentro {
    sonido_altavoz *a = nullptr;
};

Altavoz::Altavoz() : d(std::make_unique<Dentro>()) {}
Altavoz::~Altavoz() { cerrar(); }

int Altavoz::numero(const std::string &salida) {
    if (salida.empty()) return -1;
    struct Busca {
        const std::string &nombre;
        int va = 0, es = -1;
    } b{salida};
    sonido_salidas(
        [](void *dato, const char *nombre, int32_t) {
            auto *b = static_cast<Busca *>(dato);
            if (b->es < 0 && b->nombre == nombre) b->es = b->va;
            ++b->va;
        },
        &b);
    return b.es;
}

bool Altavoz::abrir(const std::string &salida, int hz) {
    d->a = sonido_altavoz_abrir(salida.c_str(), static_cast<uint32_t>(hz));
    return abierto();
}

bool Altavoz::abierto() const { return d->a != nullptr; }

void Altavoz::tocar(const std::vector<int16_t> &muestras) { sonido_altavoz_tocar(d->a, muestras.data(), muestras.size()); }

void Altavoz::pausar(bool si) {
    if (d->a) sonido_altavoz_pausar(d->a, si);
}

void Altavoz::callar() {
    if (d->a) sonido_altavoz_callar(d->a);
}

bool Altavoz::sonando() const { return d->a && sonido_altavoz_sonando(d->a); }

void Altavoz::cerrar() {
    if (d->a) sonido_altavoz_cerrar(d->a);
    d->a = nullptr;
}
