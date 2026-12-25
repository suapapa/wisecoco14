#include "shm_shim.h"
#include <sys/mman.h>

int wisecoco_shm_open_create(const char *name, int oflag, mode_t mode) {
    return shm_open(name, oflag, mode);
}
