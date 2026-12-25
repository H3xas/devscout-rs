namespace HouseDispatch
{
    public class Guarded
    {
        private readonly IParcelBus _bus;
        public Guarded(IParcelBus bus) => _bus = bus;

        public void Calls()
        {
            QuietNotice notice = new QuietNotice();
            _bus.GetPublish(notice);
            _bus.CancelPublish(notice);
            _bus.ConnectPublish(notice);
            _bus.CanPublish(notice);
            _bus.IsPublish(notice);
            _bus.HasPublish(notice);
            _bus.TryGetPublish(notice);
            _bus.TryCancelPublish(notice);
            _bus.TryConnectPublish(notice);
            _bus.TryCanPublish(notice);
            _bus.TryIsPublish(notice);
            _bus.TryHasPublish(notice);
            _bus.GetPublish<QuietNotice>(default);
            _bus.CancelPublish<QuietNotice>(default);
            _bus.ConnectPublish<QuietNotice>(default);
            _bus.CanPublish<QuietNotice>(default);
            _bus.IsPublish<QuietNotice>(default);
            _bus.HasPublish<QuietNotice>(default);
            _bus.TryGetPublish<QuietNotice>(default);
            _bus.TryCancelPublish<QuietNotice>(default);
            _bus.TryConnectPublish<QuietNotice>(default);
            _bus.TryCanPublish<QuietNotice>(default);
            _bus.TryIsPublish<QuietNotice>(default);
            _bus.TryHasPublish<QuietNotice>(default);
            _bus.GetPublish(new QuietNotice());
            _bus.CancelPublish(new QuietNotice());
            _bus.ConnectPublish(new QuietNotice());
            _bus.CanPublish(new QuietNotice());
            _bus.IsPublish(new QuietNotice());
            _bus.HasPublish(new QuietNotice());
            _bus.TryGetPublish(new QuietNotice());
            _bus.TryCancelPublish(new QuietNotice());
            _bus.TryConnectPublish(new QuietNotice());
            _bus.TryCanPublish(new QuietNotice());
            _bus.TryIsPublish(new QuietNotice());
            _bus.TryHasPublish(new QuietNotice());
        }
    }
}
