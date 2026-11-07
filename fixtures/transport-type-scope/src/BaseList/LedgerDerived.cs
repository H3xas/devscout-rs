using System;

namespace BaseList;

public class LedgerDerived : Ledger
{
    public class Ledger
    {
    }

    public void Post()
    {
        berth.GetSendEndpoint(new Uri("queue:type-scope-base-list"));
    }
}
