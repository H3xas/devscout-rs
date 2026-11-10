// before
class Plain {
// before
method() { return <span />; }
// before
get access() { return 1; }
// before
set access(value) {}
// before
arrow = () => {};
// before
scalar = 1;
unset;
object = { leaf() {} };
@first
// gap
decorated() {}
// before
following() {}
;
// before
afterSemicolon() {}
static {}
// before
afterStatic() {}
field = 1;
// before
afterField() {}
@first decoratedField = 1; plainAfterField() {}
@first decoratedMethod() {} plainAfterMethod() {}
/** before */
@first
/* gap */
last() {}
}
