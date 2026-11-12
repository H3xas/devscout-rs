export function pair() {
  const left = () => 1, right = () => 2;
  return left;
}

export function level() {
  const middle = () => {
    const deep = () => 1;
    return deep;
  };
  return middle;
}
