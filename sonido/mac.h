/* Lo que miniaudio no hace en macOS. Está en `mac.mm`; lo usan `sonido.cpp` y el crate `voz`. */
#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct mac_eco mac_eco;

/* Escucha todo lo que suena en el Mac (macOS 14.2 o más nuevo; pide el permiso de grabar el sonido del sistema).
 * Nulo si no se puede. */
mac_eco *mac_eco_abrir(uint32_t *hz);
/* Desde aquí llama a `llega` en el hilo del sonido, en mono y a `*hz`. Sin permiso llega silencio. Cero si no arranca. */
int32_t mac_eco_empezar(mac_eco *e, void (*llega)(void *dato, const float *muestras, uint32_t cuantas), void *dato);
/* Al volver ya no se llama más a `llega`. */
void mac_eco_cerrar(mac_eco *e);

/* Llama a `ver` con cada programa que tiene abierto el micrófono («com.google.Chrome»). macOS 14.2 o más nuevo. */
void mac_grabando(void (*ver)(void *dato, const char *programa), void *dato);

#ifdef __cplusplus
}
#endif
