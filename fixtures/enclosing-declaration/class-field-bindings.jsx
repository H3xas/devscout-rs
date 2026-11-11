class C {
    f = () => {
        return 1;
    };
    "plain" = async () => 2;
    wrapped = (
        () => {
            return 3;
        }
    );
    "nested" = (
        /* before */ (
            async () => 4
        ) /* after */
    );
    g = function() {
        return 5;
    };
    'named' = function localName() {
        return 6;
    };
    handlers = {
        onCancel: () => {
            const inner = (() => 7);
            return inner();
        },
        "onSave": (() => 8),
    };
    "actions" = {
        'onRun': function() {
            return 9;
        },
    };
}
