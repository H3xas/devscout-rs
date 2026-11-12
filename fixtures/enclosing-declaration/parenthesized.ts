const single = (() => 1);
const nested = (((async () => { return 2; })));
function outer() {
    const inner = (
        /* before */ (
            () => {
                const leaf = ((() => 3));
                return leaf();
            }
        ) /* after */
    );
}
class Widget {
    handle = (
        () => {
            return 4;
        }
    );
    cancel = ((async () => 5));
}
const handlers = {
    onSave: (() => 6),
    "onCancel": (
        /* before */ (
            async () => {
                return 7;
            }
        ) /* after */
    ),
};
const plain = () => 8;
const callback = (consume(() => 9));
const literal = ((42));
const wrappedFunction = ((function () {}));
const controls = { plain: () => 10, callback: (consume(() => 11)) };
