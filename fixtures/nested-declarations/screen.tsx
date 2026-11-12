function Dropzone() { return null; }
function UploadStep() {
  const createInitialData = async (file: File) => file;
  const onDrop = async (file: File) => { await createInitialData(file); };
  const useCallback = (fn: unknown) => fn;
  const captured = useCallback(() => createInitialData(null), []);
  const values = {onDrop, handler: ((onDrop))};
  return <Dropzone onDrop={((onDrop))} />;
}
function Other() { const onDrop = () => {}; return {onDrop}; }
function Repeated() { { const work = () => {}; work(); } { const work = () => {}; work(); } }
