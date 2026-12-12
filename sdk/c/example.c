/* Builds a small .flamegraph; used by CI to check the C SDK against the reader. */
#define FLAMEGRAPHER_IMPLEMENTATION
#include "flamegrapher.h"

#include <stdio.h>

int main(int argc, char **argv) {
    const char *out = argc > 1 ? argv[1] : "example.flamegraph";
    fg_writer *w = fg_new("C SDK example");
    const char *a[] = {"app", "src", "main.c"};
    const char *b[] = {"app", "LINK app"};
    uint32_t n = fg_add_stack(w, a, 3, 1500000000ull, 1);
    uint32_t h;
    fg_set_root_name(w, "all steps");
    fg_set_detail(w, n, "CC src/main.c");
    h = fg_child(w, n, "stdio.h");
    fg_add(w, h, 20000000ull, 1, 0);
    fg_set_category(w, h, fg_category(w, "header"));
    fg_add_stack(w, b, 2, 500000000ull, 1);
    fg_set_wall_ns(w, 1800000000ull);
    fg_begin(w, "live");
    fg_begin(w, "inner");
    fg_end(w);
    fg_end(w);
    if (fg_write_file(w, out) != 0) { fprintf(stderr, "write failed\n"); return 1; }
    fg_free(w);
    printf("wrote %s\n", out);
    return 0;
}
