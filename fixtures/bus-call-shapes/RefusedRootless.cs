namespace CallShapes
{
    public class RootlessBare : HarbourSender
    {
        public void Generic()
        {
            Published<CrateHeld>(default);
            Sender<CrateHeld>(default);
            Dispatcher<CrateHeld>(default);
            Postgres<CrateHeld>(default);
            IsAny<CrateHeld>(default);
            ProjectTo<CrateHeld>(default);
        }

        public void Constructed()
        {
            Published(new CrateHeld());
            Sender(new CrateHeld());
            Dispatcher(new CrateHeld());
            Postgres(new CrateHeld());
            IsAny(new CrateHeld());
            ProjectTo(new CrateHeld());
        }

        public void Identifier()
        {
            CrateHeld message = new CrateHeld();
            Published(message);
            Sender(message);
            Dispatcher(message);
            Postgres(message);
            IsAny(message);
            ProjectTo(message);
        }
    }

    public class RootlessConditional
    {
        private readonly IHarbourBus? _bus;

        public RootlessConditional(IHarbourBus bus) => _bus = bus;

        public void Generic()
        {
            _bus?.Published<CrateHeld>(default);
            _bus?.Sender<CrateHeld>(default);
            _bus?.Dispatcher<CrateHeld>(default);
            _bus?.Postgres<CrateHeld>(default);
            _bus?.IsAny<CrateHeld>(default);
            _bus?.ProjectTo<CrateHeld>(default);
        }

        public void Constructed()
        {
            _bus?.Published(new CrateHeld());
            _bus?.Sender(new CrateHeld());
            _bus?.Dispatcher(new CrateHeld());
            _bus?.Postgres(new CrateHeld());
            _bus?.IsAny(new CrateHeld());
            _bus?.ProjectTo(new CrateHeld());
        }

        public void Identifier()
        {
            CrateHeld message = new CrateHeld();
            _bus?.Published(message);
            _bus?.Sender(message);
            _bus?.Dispatcher(message);
            _bus?.Postgres(message);
            _bus?.IsAny(message);
            _bus?.ProjectTo(message);
        }
    }
}
