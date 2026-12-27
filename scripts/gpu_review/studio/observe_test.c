// Build with clang -std=c11. This test creates no Metal devices or commands.
#include <assert.h>
#define NB_REVIEW_HOST_TEST
#include "observe.m"
int main(void) {
    assert(classify(1, 1., 1.01, 100) == OK);
    for (unsigned i = 0; i < 200; ++i) {
        assert(classify(1, 1., 1.25, 100) == SLOW);
        assert(classify(1, 1., 1.917752, 100) == SLOW);
        assert(classify(1, 1., 31., 100) == SLOW);
    }
    assert(classify(1, 1., 1.02, 12) == SLOW);
    assert(classify(0, 1., 2., 100) == STOP);
    assert(classify(1, 0., 1., 100) == STOP);
    assert(classify(1, 1., 1., 100) == STOP);
    assert(classify(1, NAN, 1., 100) == STOP);
    assert(classify(1, 1., INFINITY, 100) == STOP);
}
