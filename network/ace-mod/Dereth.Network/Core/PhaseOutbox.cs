// What this world has to tell of its characters on a phasing world, waiting for the link
// (docs/network/02-link-protocol.md section 11): of each kind the latest of each character alone,
// the one that has waited longest first, and as many to a frame as it holds. While the link is behind
// nothing is taken from it: what waits here gives way to newer news, and what waits on the link does not.
//
// The order. The local lines go first, at the pace of a world's lines, but for one that waited too long
// to be an answer to anything where it is heard. Then the characters gone, held
// to no pace, so that what is said of one after it went goes after its going. Then the looks, what
// characters hold and their details, together at a pace of their own; and the states at theirs. Of a
// character whose look still waits nothing else goes. Every pace is a tenth under the hub's, so that
// the two clocks never disagree at the edge. And a frame goes only while the link has room for more:
// once what waits on it comes to the room it is given, the rest waits here.

using System.Text;

namespace Dereth.Network;

internal sealed class PhaseOutbox
{
    /// <summary>
    /// How many frames of looks, details and held items go at once: under what the hub takes at
    /// once, so that a world told of anew has every character's to it in one go.
    /// </summary>
    private const double LooksAtOnce = PhaseWire.LooksBurst * 0.9;

    /// <summary>The most local lines that wait for the link; one more drops the oldest.</summary>
    public const int MaxLinesWaiting = 50;

    /// <summary>A local line that has waited this long for the link goes nowhere, in seconds.</summary>
    public const double LineWaitSecs = 10.0;

    /// <summary>Each with when it was said.</summary>
    private readonly Queue<(PhaseSay Line, double Said)> says = new();
    private readonly SortedDictionary<string, Address> gone = new(StringComparer.Ordinal);

    // The looks, details and held items as the link writes them: written once, when they change.
    private readonly Line<string> looks = new();
    private readonly Line<string> details = new();
    private readonly Line<string> held = new();

    /// <summary>Each with when its place was given: its age counts the time it waits.</summary>
    private readonly Line<(PhaseState State, double Given)> states = new();

    private Bucket? saysPace;
    private Bucket? looksPace;
    private Bucket? statesPace;

    /// <summary>A character's look, as a `phase.look` writes it.</summary>
    public void Look(uint character, string json) => looks.Put(character, json);

    /// <summary>What the world shares of a character, as a `phase.details` writes it.</summary>
    public void Details(uint character, string json) => details.Put(character, json);

    /// <summary>What a character holds, as a `phase.held` writes it.</summary>
    public void Held(uint character, string json) => held.Put(character, json);

    /// <summary>
    /// A character's state, its place given at `given`, unless it is out of its bounds, which the hub
    /// would leave out. One still waiting is replaced, and the new one takes in what it began; a jump
    /// it takes in while the character is still in the air keeps the place it left the ground from,
    /// where its flight is reckoned from.
    /// </summary>
    public void State(uint character, PhaseState state, double given)
    {
        state = state.Rounded();
        if (PhaseWire.Wrong(state) is not null)
            return;
        if (states.TryGet(character, out var waiting))
        {
            var flies = waiting.State.Jump is not null && state is { Jump: null, Grounded: false };
            state = state.TakingIn(waiting.State);
            if (flies)
                (state, given) = (state with { Place = waiting.State.Place }, waiting.Given);
        }
        states.Put(character, (state, given));
    }

    /// <summary>A character is not to be seen elsewhere any more: nothing that waits of it goes, but that it is gone.</summary>
    public void Goes(uint character, Address who)
    {
        looks.Remove(character);
        details.Remove(character);
        held.Remove(character);
        states.Remove(character);
        gone[who.Key] = who;
    }

    /// <summary>A line a character said at `t`.</summary>
    public void Says(PhaseSay line, double t)
    {
        says.Enqueue((line, t));
        while (says.Count > MaxLinesWaiting)
            says.Dequeue();
    }

    /// <summary>
    /// The frames to send at `t`, at `rate` as the hub gave it, after `frames`, while the link takes
    /// `room` bytes more: each frame goes while any of it is left, and takes its length from it.
    /// </summary>
    public void Take(double t, Rate rate, long room, List<string> frames)
    {
        void Add(string frame)
        {
            frames.Add(frame);
            room -= Encoding.UTF8.GetByteCount(frame);
        }
        saysPace ??= new Bucket(Under(PhaseWire.SaysPerWorld), t);
        while (says.TryPeek(out var first) && t - first.Said >= LineWaitSecs)
            says.Dequeue();
        while (says.Count > 0 && room > 0 && saysPace.Take(t))
            Add(PhaseWire.Write(says.Dequeue().Line));
        while (gone.Count > 0 && room > 0)
        {
            var filling = new PhaseFilling("phase.gone", "who");
            foreach (var (key, who) in gone.ToList())
            {
                if (!filling.Add(Json.Str(who.ToString())))
                    break;
                gone.Remove(key);
            }
            Add(filling.ToString());
        }
        var under = Under(rate);
        looksPace ??= new Bucket(under with { Burst = LooksAtOnce }, t);
        looks.Take(looksPace, t, "phase.look", "looks", _ => true, json => json, () => room > 0, Add);
        bool Told(uint c) => !looks.Has(c);
        held.Take(looksPace, t, "phase.held", "held", Told, json => json, () => room > 0, Add);
        details.Take(looksPace, t, "phase.details", "details", Told, json => json, () => room > 0, Add);
        statesPace ??= new Bucket(under, t);
        // Each as old as its place is now.
        states.Take(statesPace, t, "phase.state", "states", Told,
            s => PhaseWire.StateJson(s.State with { Age = PhaseWire.AgeOf(t - s.Given) }), () => room > 0, Add);
    }

    /// <summary>
    /// Nothing waits any more: the link went, or the hub starts afresh. The paces go too: the next
    /// welcome may give another.
    /// </summary>
    public void Clear()
    {
        says.Clear();
        gone.Clear();
        looks.Clear();
        details.Clear();
        held.Clear();
        states.Clear();
        saysPace = looksPace = statesPace = null;
    }

    /// <summary>Nine tenths of a pace.</summary>
    private static Rate Under(Rate rate) => new(Math.Max(1.0, rate.Burst * 0.9), rate.PerSec * 0.9);

    /// <summary>What waits of one kind: the latest of each character, in the order they came to wait.</summary>
    private sealed class Line<T>
    {
        private readonly SortedDictionary<long, (uint Character, T Item)> turns = new();
        private readonly Dictionary<uint, long> turnOf = new();
        private long next;

        /// <summary>`item` waits for `character`, in the turn of the one that waited.</summary>
        public void Put(uint character, T item)
        {
            if (!turnOf.TryGetValue(character, out var turn))
                turnOf[character] = turn = next++;
            turns[turn] = (character, item);
        }

        public bool Has(uint character) => turnOf.ContainsKey(character);

        public bool TryGet(uint character, out T item)
        {
            if (turnOf.TryGetValue(character, out var turn))
            {
                item = turns[turn].Item;
                return true;
            }
            item = default!;
            return false;
        }

        public void Remove(uint character)
        {
            if (turnOf.Remove(character, out var turn))
                turns.Remove(turn);
        }

        public void Clear()
        {
            turns.Clear();
            turnOf.Clear();
        }

        /// <summary>
        /// Frames of what waits, as many as `pace` lets go at `t` while `room` says the link has room:
        /// messages of `type`, whose list is `list`, of the characters `ready` picks, each item as
        /// `write` has it on the link, each frame handed to `add`. Nothing is written that does not go
        /// now, but the first entry past a full frame.
        /// </summary>
        public void Take(Bucket pace, double t, string type, string list, Func<uint, bool> ready, Func<T, string> write,
            Func<bool> room, Action<string> add)
        {
            while (turns.Count > 0 && room() && pace.Has(t))
            {
                var filling = new PhaseFilling(type, list);
                var went = new List<uint>();
                foreach (var (character, item) in turns.Values)
                {
                    if (!ready(character))
                        continue;
                    if (filling.Add(write(item)))
                    {
                        went.Add(character);
                        continue;
                    }
                    // Too long for a frame of its own, which the bounds allow none to be: it goes nowhere.
                    if (filling.Count == 0)
                        went.Add(character);
                    break;
                }
                if (went.Count == 0)
                    return;
                foreach (var c in went)
                    Remove(c);
                if (filling.Count == 0)
                    continue;
                pace.Take(t);
                add(filling.ToString());
            }
        }
    }
}
