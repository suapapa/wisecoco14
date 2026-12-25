#ifndef SHM_SHIM_H
#define SHM_SHIM_H

#include <sys/types.h>

int wisecoco_shm_open_create(const char *name, int oflag, mode_t mode);

#endif
