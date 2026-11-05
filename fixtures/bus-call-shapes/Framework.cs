namespace CallShapes
{
    public interface IHarbourBus
    {
        void Publish<T>(T message);
        void Emit<T>(T message);
        void GetPublish<T>(T message);
        void TryGetPublish<T>(T message);
        void IsPublish<T>(T message);
        void TryIsPublish<T>(T message);
        void Published<T>(T message);
        void Sender<T>(T message);
        void Dispatcher<T>(T message);
        void Postgres<T>(T message);
        void IsAny<T>(T message);
        void ProjectTo<T>(T message);
        void HandlePublish<T>(T message);
        void TryHandlePublish<T>(T message);
        void BindSend<T>(T message);
        void TryBindSend<T>(T message);
    }

    public abstract class HarbourSender
    {
        protected void Publish<T>(T message) { }
        protected void Emit<T>(T message) { }
        protected void GetPublish<T>(T message) { }
        protected void TryGetPublish<T>(T message) { }
        protected void IsPublish<T>(T message) { }
        protected void TryIsPublish<T>(T message) { }
        protected void Published<T>(T message) { }
        protected void Sender<T>(T message) { }
        protected void Dispatcher<T>(T message) { }
        protected void Postgres<T>(T message) { }
        protected void IsAny<T>(T message) { }
        protected void ProjectTo<T>(T message) { }
        protected void HandlePublish<T>(T message) { }
        protected void TryHandlePublish<T>(T message) { }
        protected void BindSend<T>(T message) { }
        protected void TryBindSend<T>(T message) { }
    }

    public abstract class CrateWorkerBase<T>
    {
        public abstract void Work(T message);
    }

    public interface IHarbourRegistry
    {
        IHarbourRegistry AddCrateWorker<T>();
    }
}
