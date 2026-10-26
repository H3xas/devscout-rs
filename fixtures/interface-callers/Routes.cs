namespace Lantern;

public interface IChime
{
    void Ring();
}

public interface IAlarm
{
    void Ring();
}

public interface IQuiet
{
    void Rest();
}

public class Bell : IChime, IAlarm
{
    public void Ring() { }
}

public class Gong : IChime
{
    public void Ring() { }
}

public class Cushion : IQuiet
{
    public void Rest() { }
}

public class Unrelated
{
    public void Ring() { }
}

public class Listener
{
    public void Listen(IChime chime, IAlarm alarm)
    {
        chime.Ring();
        alarm.Ring();
    }
}

public class Registry { }
public class Wiring
{
    public void Configure(Registry registry)
    {
        registry.AddScoped<IChime, Bell>();
        registry.AddScoped<IAlarm, Bell>();
        registry.AddScoped<IChime, Gong>();
        registry.AddScoped<IQuiet, Cushion>();
    }
}
