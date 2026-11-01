using System;

namespace Ns
{
    public class Outer
    {
        public Outer()
        {
        }

        ~Outer()
        {
        }

        public int Value
        {
            get { return 1; }
            set { }
        }

        public int this[int index] => index;

        public static Outer operator +(Outer left, Outer right) => left;

        public static implicit operator int(Outer value) => 0;

        public event EventHandler Changed
        {
            add { }
            remove { }
        }

        [Obsolete]
        public void Work()
        {
        }

        public class Inner
        {
            public void Run()
            {
                int Local(int x) => x + 1;
                Action act = () => Local(1);
                act();
            }
        }
    }
}
