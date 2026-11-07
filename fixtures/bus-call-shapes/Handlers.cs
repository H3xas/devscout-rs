namespace CallShapes
{
    public class CrateArrived { }
    public class CrateHeld { }
    public class CrateReturned { }

    public class ArrivedWorker : CrateWorkerBase<CrateArrived>
    {
        public override void Work(CrateArrived message) { }
    }

    public class HeldWorker : CrateWorkerBase<CrateHeld>
    {
        public override void Work(CrateHeld message) { }
    }

    public class ReturnedWorker : CrateWorkerBase<CrateReturned>
    {
        public override void Work(CrateReturned message) { }
    }

    public static class Installation
    {
        public static void Install(IHarbourRegistry registry)
        {
            registry.AddCrateWorker<ArrivedWorker>();
            registry.AddCrateWorker<HeldWorker>();
            registry.AddCrateWorker<ReturnedWorker>();
        }
    }
}
