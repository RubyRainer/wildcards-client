-- Wild Cards of Azeroth: there are no classes. Every character is a Hero.
--
-- The character creation screen keeps the race, gender and looks but hides
-- the class buttons; the class panel describes the Hero instead. Underneath a
-- Hero is the first class every race has (warrior), which the server also
-- enforces, and the client calls that class "Hero" everywhere.
--
-- Wild Cards: Classes, the class realm, keeps the classes: there the screen
-- is the game's own, with every class button.

WILDCARDS_HERO_NAME = "Hero";
WILDCARDS_HERO_TEXT = "              Heroes have no class. Every level up deals you cards: abilities from every class's spellbook, "
    .. "talents from every tree and permanent stat upgrades. You start with two random abilities, can wear any armor "
    .. "and use any weapon, and build the rest of your hero one card at a time.";

-- Whether the realm picked is Wild Cards: Classes.
function WildCards_IsClassRealm()
    local name = GetServerName and GetServerName();
    return name ~= nil and strfind(name, "Classes", 1, true) ~= nil;
end

local function HideClassButtons()
    for i = 1, MAX_CLASSES_PER_RACE do
        local button = getglobal("CharacterCreateClassButton" .. i);
        if ( button ) then
            button:Hide();
        end
    end
end

local function ShowHero()
    if ( CharacterCreateClassLabel ) then
        CharacterCreateClassLabel:SetText(WILDCARDS_HERO_NAME);
    end
    if ( CharacterCreateClassText ) then
        CharacterCreateClassText:SetText(WILDCARDS_HERO_TEXT);
    end
    if ( CharacterCreateClassIcon ) then
        CharacterCreateClassIcon:SetTexture("Interface\\Icons\\INV_Misc_Ticket_Darkmoon_01");
        CharacterCreateClassIcon:SetTexCoord(0.07, 0.93, 0.07, 0.93);
    end
    if ( CharacterCreateClassScrollFrame ) then
        CharacterCreateClassScrollFrame:UpdateScrollChildRect();
    end
end

if ( CharacterCreateEnumerateClasses ) then
    local EnumerateClasses = CharacterCreateEnumerateClasses;
    function CharacterCreateEnumerateClasses(...)
        EnumerateClasses(unpack(arg));
        if ( not WildCards_IsClassRealm() ) then
            HideClassButtons();
        end
    end
end

if ( SetCharacterClass ) then
    local SetClass = SetCharacterClass;
    function SetCharacterClass(id)
        if ( WildCards_IsClassRealm() ) then
            SetClass(id);
            return;
        end
        -- Always the first class on the race's list: the warrior every race has.
        SetSelectedClass(1);
        SetClass(1);
        HideClassButtons();
        ShowHero();
    end
end

if ( CharacterClass_OnClick ) then
    local ClassOnClick = CharacterClass_OnClick;
    function CharacterClass_OnClick(id)
        if ( WildCards_IsClassRealm() ) then
            ClassOnClick(id);
            return;
        end
        SetCharacterClass(1);
    end
end
