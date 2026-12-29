// El altavoz de la voz natural: una versión para Windows (altavoz_windows.cpp) y otra para los demás (altavoz_otros.cpp).
#pragma once

#include <cstdint>
#include <memory>
#include <string>
#include <vector>

class Altavoz {
public:
    Altavoz();
    ~Altavoz();
    // Por la salida que se llama así (UTF-8); si está vacía o ya no está conectada, por la del sistema.
    bool abrir(const std::string &salida, int hz);
    bool abierto() const;
    void tocar(const std::vector<int16_t> &muestras);
    void pausar(bool si);
    // Se calla ya y olvida lo que faltaba.
    void callar();
    bool sonando() const;
    void cerrar();

    // El número de esa salida, o -1 si va a sonar por la del sistema.
    static int numero(const std::string &salida);

private:
    struct Dentro;
    std::unique_ptr<Dentro> d;
};
