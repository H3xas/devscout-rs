namespace CallShapes
{
    public class BareCalls : HarbourSender
    {
        public void SeedGeneric() => Publish<CrateArrived>(default);

        public void SeedConstructed() => Publish(new CrateArrived());

        public void SeedIdentifier()
        {
            CrateArrived message = new CrateArrived();
            Publish(message);
        }

        public void RootedGeneric() => Emit<CrateHeld>(default);

        public void RootedConstructed() => Emit(new CrateHeld());

        public void RootedIdentifier()
        {
            CrateHeld message = new CrateHeld();
            Emit(message);
        }
    }
}
