function one(a) {}
function two(a, b) { return a + b; }
function three(a, b = 1, c = foo(x)) { return; }
var anon = function (p, q) {};
var named = function nm(r) {};
function multi(first,
               second,
               third) {
  return first;
}
function multi2(
  alpha,
  beta, gamma,
  delta
) {}
call(function (cb) {
  cb(1,
     2);
});
function spaced ( x , y ) { }
function empty() {}
var o = { m: function (arg) {} };
function dflt(a = 1,
              b = 2) {}
