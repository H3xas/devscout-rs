namespace CallShapes
{
    public class HandleBindBare : HarbourSender
    {
        public void Generic()
        {
            HandlePublish<CrateArrived>(default);
            TryHandlePublish<CrateArrived>(default);
            BindSend<CrateArrived>(default);
            TryBindSend<CrateArrived>(default);
        }

        public void Constructed()
        {
            HandlePublish(new CrateArrived());
            TryHandlePublish(new CrateArrived());
            BindSend(new CrateArrived());
            TryBindSend(new CrateArrived());
        }

        public void Identifier()
        {
            CrateArrived message = new CrateArrived();
            HandlePublish(message);
            TryHandlePublish(message);
            BindSend(message);
            TryBindSend(message);
        }
    }

    public class HandleBindConditional
    {
        private readonly IHarbourBus? _bus;

        public HandleBindConditional(IHarbourBus bus) => _bus = bus;

        public void Generic()
        {
            _bus?.HandlePublish<CrateArrived>(default);
            _bus?.TryHandlePublish<CrateArrived>(default);
            _bus?.BindSend<CrateArrived>(default);
            _bus?.TryBindSend<CrateArrived>(default);
        }

        public void Constructed()
        {
            _bus?.HandlePublish(new CrateArrived());
            _bus?.TryHandlePublish(new CrateArrived());
            _bus?.BindSend(new CrateArrived());
            _bus?.TryBindSend(new CrateArrived());
        }

        public void Identifier()
        {
            CrateArrived message = new CrateArrived();
            _bus?.HandlePublish(message);
            _bus?.TryHandlePublish(message);
            _bus?.BindSend(message);
            _bus?.TryBindSend(message);
        }
    }
}
