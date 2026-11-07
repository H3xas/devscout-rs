namespace CallShapes
{
    public class Wrapper : HarbourSender
    {
        public void Forward<T>(T message) => Publish(message);

        public void MemberCall() => this.Forward<CrateReturned>(new CrateReturned());

        public void BareCall() => Forward<CrateReturned>(new CrateReturned());
    }
}
