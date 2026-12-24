// What the conformance suite's world checks of phasing (`network/conformance/src/world.rs`) hold any
// world to, each under its name there and step by step as it goes there, with the harness in the place
// of the hub and of the players' clients: the suite drives a world in its own process, which an ACE mod
// cannot be. The other phasing checks go into each of these further.

namespace Dereth.Network.Harness;

internal static partial class PhaseChecks
{
    private static void Suite(Checks c)
    {
        void Check(string name, bool holds) => c.Check("units/phase-suite", holds, name);

        // The world's own character.
        {
            var (w, link, clock) = World();
            var blocks = link.SentPhase().OfType<PhaseView>().Last().Blocks;
            link.Down(1);
            link.Up(2);
            Step(w, clock, 0.2);
            var mark = link.Sent.Count;
            link.Frame(2, new Welcome(Wire.Protocol, "alpha", "hub test", [new WorldInfo("bravo", "BRAVO", true)], [Wire.GlobalRoom], Limits.Default));
            Step(w, clock, 1);
            Check("the_view_goes_after_each_welcome", blocks.Count >= 2 && link.SentPhase(mark).OfType<PhaseView>().Any(v => v.Blocks.SequenceEqual(blocks)));
        }
        {
            var (w, link, clock) = World();
            Hub(link, new PhaseWatched([0xA9B4]));
            Step(w, clock, 1);
            var sent = link.SentPhase();
            int First<T>(Func<T, bool> of) => sent.FindIndex(m => m is T t && of(t));
            var look = First<PhaseLooks>(l => l.Looks.Any(x => x.Who.ToString() == "Ann@alpha"));
            Check("what_the_world_shares_goes_after_the_look",
                look >= 0 && look < First<PhaseDetailsMessage>(d => d.Details.Any(x => x.Who.ToString() == "Ann@alpha" && x.Level == 126)));
            var state = First<PhaseStates>(s => s.States.Any(x => x.Who.ToString() == "Ann@alpha"));

            var mark = link.Sent.Count;
            w.World.LocalSaid(Ann, PhaseSpeech.Say, "evening all");
            Step(w, clock, 0.5);
            Check("a_characters_local_line_goes_to_the_hub",
                link.SentPhase(mark).OfType<PhaseSay>().Any(y => y.Who.ToString() == "Ann@alpha" && y is { How: PhaseSpeech.Say, Text: "evening all" }));

            mark = link.Sent.Count;
            w.World.Dn(Ann, ["phase", "off"]);
            Step(w, clock, 1);
            Check("a_character_is_published_look_first_and_gone_when_it_stops",
                look >= 0 && look < state && link.SentPhase(mark).OfType<PhaseGone>().Any(g => g.Who.Any(x => x.ToString() == "Ann@alpha")));
        }

        // A character of another world, shown to it.
        {
            var (w, link, clock, bob, _) = Bob();
            Check("a_character_of_another_world_is_shown_where_it_stands_and_goes",
                Creates(w, Ann) is [{ Name: "Bob@bravo", Exact: true } made] && made.Id == bob && StandIns.IsStandIn(bob)
                && made.Place is { Cell: Here, X: 80, Y: 10 } && GoesWith(new PhaseGone([A("Bob@bravo")])));

            bool GoesWith(PhaseMessage m)
            {
                Hub(link, m);
                Step(w, clock, 1);
                return Deletes(w, Ann).Contains(bob);
            }
        }
        {
            var (w, link, clock, bob, on) = Bob();
            Hub(link, new PhaseSay(A("Bob@bravo"), PhaseSpeech.Say, "evening all"));
            Step(w, clock, 0.5);
            Check("a_phantoms_line_is_heard_from_it",
                w.Host.Shown.Any(s => s is { To: Ann, Kind: "hear-speech", Text: "evening all", Name: "Bob@bravo" } && s.Id == bob));
            Check("an_effect_plays_on_the_phantom", on(Bobs(80, 10) with { Effects = [new PhaseEffect(138)] }, 0.5)
                .Any(m => m.Opcode == PhantomOpcodes.PlayScript && ReadPlayed(m.Body) is { Type: 138, Exact: true } e && e.Id == bob));

            Hub(link, new PhaseDetailsMessage([new PhaseDetails(A("Bob@bravo"), 126, 1, 2, "the Bloodletter", HerFace)]));
            Step(w, clock, 0.5);
            Check("examining_a_phantom_shows_an_items_page_naming_its_world",
                w.World.AppraisePhantom(Ann, bob) && w.Host.Events is [(Ann, PhantomOpcodes.AppraiseInfo, var page)]
                && ReadAppraisal(page) is { Exact: true, Success: 1 } a && a.Id == bob && (a.Flags & 0x100) == 0
                && a.Strings.Contains((52, "Bob")) && a.Strings.Contains((15, "This player is on another world.\nWorld: BRAVO"))
                && a.Strings.Contains((5, "the Bloodletter")) && a.Ints.Contains((25, 126)) && a.Ints.Contains((113, 2))
                && a.Ints.All(i => i.Key != 188) && a.DataIds.SequenceEqual(HerFaceIds));
        }
        {
            var (w, link, clock, bob, _) = Bob();
            void Holds(params PhaseHeldItem[] items)
            {
                Hub(link, new PhaseHeldMessage([new PhaseHeld(A("Bob@bravo"), items)]));
                Step(w, clock, 0.5);
            }
            Holds(Staff);
            var staff = w.Host.GameTo(Ann).Where(g => g.Opcode == PhantomOpcodes.Create && StandIns.IsHeld(IdOf(g.Body))).Select(g => ReadHeldCreate(g.Body)).ToList();
            Holds();
            Check("a_phantom_holds_what_its_world_says_it_holds",
                staff is [{ Location: 1, Exact: true } s] && s.Parent == bob && Deletes(w, Ann).Contains(s.Id));
        }

        // How it moves.
        {
            var (w, _, _, _, on) = Bob();
            var made = Creates(w, Ann);
            var (leaps, lands) = (on(Bobs(80, 10) with { Grounded = false, Jump = new PhaseVelocity(0, 4, 6) }, 0.5), on(Bobs(80, 10), 0.5));
            // Neither its jump nor its landing makes its body another.
            Check("a_phantom_falls_and_is_held_at_edges_as_any_player_is", made is [{ State: Falls }]
                && leaps.Any(m => m.Opcode == PhantomOpcodes.Vector) && lands.Count > 0 && leaps.Concat(lands).All(m => m.Opcode != PhantomOpcodes.SetState));
        }
        {
            var (_, _, _, _, on) = Bob(heading: 0);
            on(Bobs(80, 10, Jogging, heading: 0), 3);
            on(Bobs(80, 12.3, heading: 0), 0.5);
            // Its stop ended 1.7 meters on, a second after it stopped; and, standing a while, three steps on.
            var (slid, walked) = (on(Bobs(80, 14, heading: 0), 1), on(Bobs(80, 17, heading: 0), 3));
            Check("a_phantom_that_stops_is_slid_and_a_walk_arrives_by_its_place", Glide(slid, 80, 14, 0)
                && walked is [{ Opcode: PhantomOpcodes.Motion } m] && MovementType(m.Body) == 7
                && ReadWalk(m.Body) is { Exact: true } to && Math.Abs(to.ToObject - 0.3) < 1e-6 && (to.Flags & 0x400) == 0);
        }
        {
            var (_, _, _, _, on) = Bob(heading: 0);
            Check("a_phantom_far_from_its_next_place_is_put_there", Glide(on(Bobs(80, 24, heading: 0), 3), 80, 24, 1));
        }
        {
            var (_, _, _, bob, on) = Bob();
            Check("a_jump_sets_the_phantom_flying", on(Bobs(80, 10) with { Grounded = false, Jump = new PhaseVelocity(0, 4, 6) }, 0.5)
                .Any(m => m.Opcode == PhantomOpcodes.Vector && ReadVector(m.Body) is { X: 0, Y: 4, Z: 6, Exact: true } v && v.Id == bob));
        }
    }
}
