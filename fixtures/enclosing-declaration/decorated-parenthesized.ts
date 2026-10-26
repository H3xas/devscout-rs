class Widget {
    @mark
    // Between decorator and binding
    handle = (
        /* Before the arrow */
        async () => {
            const inner = (() => 1);
            return inner();
        }
    );
}
