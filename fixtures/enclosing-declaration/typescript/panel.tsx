export function Panel(props: { title: string }) {
  const handleClick = () => {
    return props.title;
  };
  return <button onClick={handleClick}>{props.title}</button>;
}
