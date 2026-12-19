#define FOO 1
#define ADD(a, b) a + b
#if defined(FOO) && defined BAR
#elif defined(X)
#endif
#include <stdio.h>
#error Something bad
#warning Careful
#pragma once
  #define INDENTED 1
#ifdef NAME
#undef NAME
