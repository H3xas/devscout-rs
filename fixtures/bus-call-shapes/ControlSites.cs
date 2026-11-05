namespace CallShapes
{
    public class ControlSites
    {
        private readonly IHarbourBus _bus;

        public ControlSites(IHarbourBus bus) => _bus = bus;

        public void Arrived() => _bus.Publish<CrateArrived>(default);

        public void Held() => _bus.Emit(new CrateHeld());

        public void Returned() => _bus.Publish(new CrateReturned());
    }
}
