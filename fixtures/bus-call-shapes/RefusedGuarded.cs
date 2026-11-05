namespace CallShapes
{
    public class GuardedBare : HarbourSender
    {
        public void Generic()
        {
            GetPublish<CrateArrived>(default);
            TryGetPublish<CrateArrived>(default);
            IsPublish<CrateArrived>(default);
            TryIsPublish<CrateArrived>(default);
        }

        public void Constructed()
        {
            GetPublish(new CrateArrived());
            TryGetPublish(new CrateArrived());
            IsPublish(new CrateArrived());
            TryIsPublish(new CrateArrived());
        }

        public void Identifier()
        {
            CrateArrived message = new CrateArrived();
            GetPublish(message);
            TryGetPublish(message);
            IsPublish(message);
            TryIsPublish(message);
        }
    }

    public class GuardedConditional
    {
        private readonly IHarbourBus? _bus;

        public GuardedConditional(IHarbourBus bus) => _bus = bus;

        public void Generic()
        {
            _bus?.GetPublish<CrateArrived>(default);
            _bus?.TryGetPublish<CrateArrived>(default);
            _bus?.IsPublish<CrateArrived>(default);
            _bus?.TryIsPublish<CrateArrived>(default);
        }

        public void Constructed()
        {
            _bus?.GetPublish(new CrateArrived());
            _bus?.TryGetPublish(new CrateArrived());
            _bus?.IsPublish(new CrateArrived());
            _bus?.TryIsPublish(new CrateArrived());
        }

        public void Identifier()
        {
            CrateArrived message = new CrateArrived();
            _bus?.GetPublish(message);
            _bus?.TryGetPublish(message);
            _bus?.IsPublish(message);
            _bus?.TryIsPublish(message);
        }
    }
}
