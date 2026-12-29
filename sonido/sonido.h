/* El sonido en Linux y macOS: altavoz, micrófono y lista de salidas, sobre miniaudio (0.11.26, dominio público o MIT-0).
 * Lo usan flexDive (crate `voz`) y la voz natural (`boca`), así las salidas se llaman igual en los dos.
 * En Windows no se usa: allí cada uno habla con Windows.
 * Los textos van en UTF-8. Un puntero nulo o un número negativo es un fallo. */
#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct sonido_altavoz sonido_altavoz;
typedef struct sonido_microfono sonido_microfono;

/* Llama a `ver` con cada salida conectada. Devuelve cuántas hay. */
int32_t sonido_salidas(void (*ver)(void *dato, const char *nombre, int32_t predeterminada), void *dato);

/* Por la salida que se llama así; si está vacía o ya no está, por la del sistema. 16 bits, mono. */
sonido_altavoz *sonido_altavoz_abrir(const char *salida, uint32_t hz);
/* Pone las muestras a la cola y vuelve enseguida. */
void sonido_altavoz_tocar(sonido_altavoz *a, const int16_t *muestras, size_t cuantas);
void sonido_altavoz_pausar(sonido_altavoz *a, int32_t si);
/* Se calla ya y olvida lo que faltaba; también quita la pausa. */
void sonido_altavoz_callar(sonido_altavoz *a);
/* 1 mientras quede algo por oír. */
int32_t sonido_altavoz_sonando(sonido_altavoz *a);
void sonido_altavoz_cerrar(sonido_altavoz *a);

/* El micrófono del sistema, mono y a `hz`. */
sonido_microfono *sonido_microfono_abrir(uint32_t hz);
/* Lo que está sonando por una salida (la del sistema si está vacía o ya no está), mono y a `hz`: sirve para restar el eco.
 * Con PulseAudio, PipeWire o macOS 14.2 (ahí, todo lo que suena, sea cual sea la salida); si no se puede, nulo. Se lee y se cierra como un micrófono. */
sonido_microfono *sonido_eco_abrir(const char *salida, uint32_t hz);
/* Espera hasta `espera_ms` y copia lo que haya (0 si no llegó nada; -1 si se cortó). */
int32_t sonido_microfono_leer(sonido_microfono *m, float *muestras, int32_t caben, int32_t espera_ms);
void sonido_microfono_cerrar(sonido_microfono *m);

#ifdef __cplusplus
}
#endif
