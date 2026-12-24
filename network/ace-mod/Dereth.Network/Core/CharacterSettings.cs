// Whether a character is on the network, and whether it phases.
//
// Every character starts off the network. `/dn on` puts one character on it, and `/dn off` takes it
// off again. On the network a character is seen online by anyone, told by anyone and listed in the
// network's directory; squelches, the operator's blocks and Appear Offline still have their say. It
// is per character, so a character its player keeps off the network stays private.
//
// On a world that phases, a character on the network also sees players of other worlds standing
// where it stands, and is seen by them, until its player turns that off (`/dn phase off`). The
// choice is kept while the character is off the network.

namespace Dereth.Network;

public readonly record struct CharacterSettings(bool On, bool Phase = true)
{
    /// <summary>A character off the network, as every character starts.</summary>
    public static readonly CharacterSettings Off = new(false);

    /// <summary>A character on the network.</summary>
    public static readonly CharacterSettings OnNetwork = new(true);
}
