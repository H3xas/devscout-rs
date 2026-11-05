namespace CallShapes
{
    public class ConditionalCalls
    {
        private readonly IHarbourBus? _bus;

        public ConditionalCalls(IHarbourBus bus) => _bus = bus;

        public void SeedGeneric() => _bus?.Publish<CrateArrived>(default);

        public void SeedConstructed() => _bus?.Publish(new CrateArrived());

        public void SeedIdentifier()
        {
            CrateArrived message = new CrateArrived();
            _bus?.Publish(message);
        }

        public void RootedGeneric() => _bus?.Emit<CrateHeld>(default);

        public void RootedConstructed() => _bus?.Emit(new CrateHeld());

        public void RootedIdentifier()
        {
            CrateHeld message = new CrateHeld();
            _bus?.Emit(message);
        }
    }
}
