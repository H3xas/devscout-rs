const handlers = {
  onSubmit() {
    return 1;
  },
  onCancel: () => {
    return 2;
  },
};

export function outer() {
  const inner = () => {
    return handlers.onSubmit();
  };
  return inner;
}
