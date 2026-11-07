namespace CallShapes
{
    public class RootedRelay : HarbourSender
    {
        public void Relay<T>(T message) => Emit(message);

        public void Call() => Relay<CrateReturned>(new CrateReturned());
    }
}
