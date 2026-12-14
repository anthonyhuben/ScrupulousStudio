//! Bundled Open Peeps illustrations used by the title-page picker.

use scrupulous_studio_doc::TitleImage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenPeepKind {
    People,
    Parts,
}

pub(crate) struct OpenPeepAsset {
    pub(crate) name: &'static str,
    pub(crate) category: &'static str,
    pub(crate) search: &'static str,
    pub(crate) kind: OpenPeepKind,
    pub(crate) svg: &'static str,
}

pub(crate) static ASSETS: &[OpenPeepAsset] = &[
    OpenPeepAsset {
        name: "Bust",
        category: "Mix and match · A Person",
        search: "flat_assets/separate_atoms/a person/bust.svg bust mix and match · a person",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/a person/bust.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sitting",
        category: "Mix and match · A Person",
        search: "flat_assets/separate_atoms/a person/sitting.svg sitting mix and match · a person",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/a person/sitting.svg"
        ),
    },
    OpenPeepAsset {
        name: "Standing",
        category: "Mix and match · A Person",
        search: "flat_assets/separate_atoms/a person/standing.svg standing mix and match · a person",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/a person/standing.svg"
        ),
    },
    OpenPeepAsset {
        name: "* None",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/* none.svg * none mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/* None.svg"
        ),
    },
    OpenPeepAsset {
        name: "Eyepatch",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/eyepatch.svg eyepatch mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Eyepatch.svg"
        ),
    },
    OpenPeepAsset {
        name: "Glasses 2",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/glasses 2.svg glasses 2 mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Glasses 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Glasses 3",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/glasses 3.svg glasses 3 mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Glasses 3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Glasses 4",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/glasses 4.svg glasses 4 mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Glasses 4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Glasses 5",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/glasses 5.svg glasses 5 mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Glasses 5.svg"
        ),
    },
    OpenPeepAsset {
        name: "Glasses",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/glasses.svg glasses mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Glasses.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sunglasses 2",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/sunglasses 2.svg sunglasses 2 mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Sunglasses 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sunglasses",
        category: "Mix and match · Accessories",
        search: "flat_assets/separate_atoms/accessories/sunglasses.svg sunglasses mix and match · accessories",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/accessories/Sunglasses.svg"
        ),
    },
    OpenPeepAsset {
        name: "Blazer Black Tee",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/blazer black tee.svg blazer black tee mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Blazer Black Tee.svg"
        ),
    },
    OpenPeepAsset {
        name: "Button Shirt 1",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/button shirt 1.svg button shirt 1 mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Button Shirt 1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Button Shirt 2",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/button shirt 2.svg button shirt 2 mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Button Shirt 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Coffee",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/coffee.svg coffee mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Coffee.svg"),
    },
    OpenPeepAsset {
        name: "Device",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/device.svg device mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Device.svg"),
    },
    OpenPeepAsset {
        name: "Dress",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/dress.svg dress mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Dress.svg"),
    },
    OpenPeepAsset {
        name: "Explaining",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/explaining.svg explaining mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Explaining.svg"
        ),
    },
    OpenPeepAsset {
        name: "Fur Jacket",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/fur jacket.svg fur jacket mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Fur Jacket.svg"
        ),
    },
    OpenPeepAsset {
        name: "Gaming",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/gaming.svg gaming mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Gaming.svg"),
    },
    OpenPeepAsset {
        name: "Gym Shirt",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/gym shirt.svg gym shirt mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Gym Shirt.svg"
        ),
    },
    OpenPeepAsset {
        name: "Hoodie",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/hoodie.svg hoodie mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Hoodie.svg"),
    },
    OpenPeepAsset {
        name: "Killer",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/killer.svg killer mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Killer.svg"),
    },
    OpenPeepAsset {
        name: "Macbook",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/macbook.svg macbook mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Macbook.svg"),
    },
    OpenPeepAsset {
        name: "Paper",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/paper.svg paper mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Paper.svg"),
    },
    OpenPeepAsset {
        name: "Pointing Up",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/pointing up.svg pointing up mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Pointing Up.svg"
        ),
    },
    OpenPeepAsset {
        name: "Polka Dot Jacket",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/polka dot jacket.svg polka dot jacket mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Polka Dot Jacket.svg"
        ),
    },
    OpenPeepAsset {
        name: "Polo And Sweater",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/polo and sweater.svg polo and sweater mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Polo and Sweater.svg"
        ),
    },
    OpenPeepAsset {
        name: "Shirt And Coat",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/shirt and coat.svg shirt and coat mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Shirt and Coat.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sporty Tee",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/sporty tee.svg sporty tee mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Sporty Tee.svg"
        ),
    },
    OpenPeepAsset {
        name: "Striped Pocket Tee",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/striped pocket tee.svg striped pocket tee mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Striped Pocket Tee.svg"
        ),
    },
    OpenPeepAsset {
        name: "Striped Tee",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/striped tee.svg striped tee mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Striped Tee.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sweater Dots",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/sweater dots.svg sweater dots mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Sweater Dots.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sweater",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/sweater.svg sweater mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Sweater.svg"),
    },
    OpenPeepAsset {
        name: "Tee 1",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/tee 1.svg tee 1 mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Tee 1.svg"),
    },
    OpenPeepAsset {
        name: "Tee 2",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/tee 2.svg tee 2 mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Tee 2.svg"),
    },
    OpenPeepAsset {
        name: "Tee Arms Crossed",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/tee arms crossed.svg tee arms crossed mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Tee Arms Crossed.svg"
        ),
    },
    OpenPeepAsset {
        name: "Tee Selena",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/tee selena.svg tee selena mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Tee Selena.svg"
        ),
    },
    OpenPeepAsset {
        name: "Thunder T-shirt",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/thunder t-shirt.svg thunder t-shirt mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Thunder T-Shirt.svg"
        ),
    },
    OpenPeepAsset {
        name: "Turtleneck",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/turtleneck.svg turtleneck mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Turtleneck.svg"
        ),
    },
    OpenPeepAsset {
        name: "Whatever",
        category: "Mix and match · Body",
        search: "flat_assets/separate_atoms/body/whatever.svg whatever mix and match · body",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/body/Whatever.svg"
        ),
    },
    OpenPeepAsset {
        name: "Angry With Fang",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/angry with fang.svg angry with fang mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Angry with Fang.svg"
        ),
    },
    OpenPeepAsset {
        name: "Awe",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/awe.svg awe mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Awe.svg"),
    },
    OpenPeepAsset {
        name: "Blank",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/blank.svg blank mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Blank.svg"),
    },
    OpenPeepAsset {
        name: "Calm",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/calm.svg calm mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Calm.svg"),
    },
    OpenPeepAsset {
        name: "Cheeky",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/cheeky.svg cheeky mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Cheeky.svg"),
    },
    OpenPeepAsset {
        name: "Concerned Fear",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/concerned fear.svg concerned fear mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Concerned Fear.svg"
        ),
    },
    OpenPeepAsset {
        name: "Concerned",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/concerned.svg concerned mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Concerned.svg"
        ),
    },
    OpenPeepAsset {
        name: "Contempt",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/contempt.svg contempt mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Contempt.svg"
        ),
    },
    OpenPeepAsset {
        name: "Cute",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/cute.svg cute mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Cute.svg"),
    },
    OpenPeepAsset {
        name: "Cyclops",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/cyclops.svg cyclops mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Cyclops.svg"),
    },
    OpenPeepAsset {
        name: "Driven",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/driven.svg driven mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Driven.svg"),
    },
    OpenPeepAsset {
        name: "Eating Happy",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/eating happy.svg eating happy mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Eating Happy.svg"
        ),
    },
    OpenPeepAsset {
        name: "Explaining",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/explaining.svg explaining mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Explaining.svg"
        ),
    },
    OpenPeepAsset {
        name: "Eyes Closed",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/eyes closed.svg eyes closed mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Eyes Closed.svg"
        ),
    },
    OpenPeepAsset {
        name: "Fear",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/fear.svg fear mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Fear.svg"),
    },
    OpenPeepAsset {
        name: "Hectic",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/hectic.svg hectic mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Hectic.svg"),
    },
    OpenPeepAsset {
        name: "Loving Grin 1",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/loving grin 1.svg loving grin 1 mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Loving Grin 1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Loving Grin 2",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/loving grin 2.svg loving grin 2 mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Loving Grin 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Monster",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/monster.svg monster mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Monster.svg"),
    },
    OpenPeepAsset {
        name: "Old",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/old.svg old mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Old.svg"),
    },
    OpenPeepAsset {
        name: "Rage",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/rage.svg rage mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Rage.svg"),
    },
    OpenPeepAsset {
        name: "Serious",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/serious.svg serious mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Serious.svg"),
    },
    OpenPeepAsset {
        name: "Smile Big",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/smile big.svg smile big mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Smile Big.svg"
        ),
    },
    OpenPeepAsset {
        name: "Smile Lol",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/smile lol.svg smile lol mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Smile LOL.svg"
        ),
    },
    OpenPeepAsset {
        name: "Smile Teeth Gap",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/smile teeth gap.svg smile teeth gap mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Smile Teeth Gap.svg"
        ),
    },
    OpenPeepAsset {
        name: "Smile",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/smile.svg smile mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Smile.svg"),
    },
    OpenPeepAsset {
        name: "Solemn",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/solemn.svg solemn mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Solemn.svg"),
    },
    OpenPeepAsset {
        name: "Suspicious",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/suspicious.svg suspicious mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Suspicious.svg"
        ),
    },
    OpenPeepAsset {
        name: "Tired",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/tired.svg tired mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Tired.svg"),
    },
    OpenPeepAsset {
        name: "Very Angry",
        category: "Mix and match · Face",
        search: "flat_assets/separate_atoms/face/very angry.svg very angry mix and match · face",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/face/Very Angry.svg"
        ),
    },
    OpenPeepAsset {
        name: "* None",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/* none.svg * none mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/* None.svg"
        ),
    },
    OpenPeepAsset {
        name: "Chin",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/chin.svg chin mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Chin.svg"
        ),
    },
    OpenPeepAsset {
        name: "Full 2",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/full 2.svg full 2 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Full 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Full 3",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/full 3.svg full 3 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Full 3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Full 4",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/full 4.svg full 4 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Full 4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Full",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/full.svg full mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Full.svg"
        ),
    },
    OpenPeepAsset {
        name: "Goatee 1",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/goatee 1.svg goatee 1 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Goatee 1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Goatee 2",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/goatee 2.svg goatee 2 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Goatee 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 1",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 1.svg moustache 1 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 2",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 2.svg moustache 2 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 3",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 3.svg moustache 3 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 4",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 4.svg moustache 4 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 5",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 5.svg moustache 5 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 5.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 6",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 6.svg moustache 6 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 6.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 7",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 7.svg moustache 7 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 7.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 8",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 8.svg moustache 8 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 8.svg"
        ),
    },
    OpenPeepAsset {
        name: "Moustache 9",
        category: "Mix and match · Facial-hair",
        search: "flat_assets/separate_atoms/facial-hair/moustache 9.svg moustache 9 mix and match · facial-hair",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/facial-hair/Moustache 9.svg"
        ),
    },
    OpenPeepAsset {
        name: "Afro",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/afro.svg afro mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Afro.svg"),
    },
    OpenPeepAsset {
        name: "Bangs 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/bangs 2.svg bangs 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Bangs 2.svg"),
    },
    OpenPeepAsset {
        name: "Bangs",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/bangs.svg bangs mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Bangs.svg"),
    },
    OpenPeepAsset {
        name: "Bantu Knots",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/bantu knots.svg bantu knots mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Bantu Knots.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bear",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/bear.svg bear mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Bear.svg"),
    },
    OpenPeepAsset {
        name: "Bun 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/bun 2.svg bun 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Bun 2.svg"),
    },
    OpenPeepAsset {
        name: "Bun",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/bun.svg bun mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Bun.svg"),
    },
    OpenPeepAsset {
        name: "Buns",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/buns.svg buns mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Buns.svg"),
    },
    OpenPeepAsset {
        name: "Cornrows 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/cornrows 2.svg cornrows 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Cornrows 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Cornrows",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/cornrows.svg cornrows mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Cornrows.svg"
        ),
    },
    OpenPeepAsset {
        name: "Flat Top Long",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/flat top long.svg flat top long mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Flat Top Long.svg"
        ),
    },
    OpenPeepAsset {
        name: "Flat Top",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/flat top.svg flat top mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Flat Top.svg"
        ),
    },
    OpenPeepAsset {
        name: "Gray Bun",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/gray bun.svg gray bun mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Gray Bun.svg"
        ),
    },
    OpenPeepAsset {
        name: "Gray Medium",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/gray medium.svg gray medium mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Gray Medium.svg"
        ),
    },
    OpenPeepAsset {
        name: "Gray Short",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/gray short.svg gray short mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Gray Short.svg"
        ),
    },
    OpenPeepAsset {
        name: "Hijab",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/hijab.svg hijab mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Hijab.svg"),
    },
    OpenPeepAsset {
        name: "Long Afro",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/long afro.svg long afro mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Long Afro.svg"
        ),
    },
    OpenPeepAsset {
        name: "Long Bangs",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/long bangs.svg long bangs mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Long Bangs.svg"
        ),
    },
    OpenPeepAsset {
        name: "Long Curly",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/long curly.svg long curly mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Long Curly.svg"
        ),
    },
    OpenPeepAsset {
        name: "Long",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/long.svg long mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Long.svg"),
    },
    OpenPeepAsset {
        name: "Medium 1",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/medium 1.svg medium 1 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Medium 1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Medium 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/medium 2.svg medium 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Medium 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Medium 3",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/medium 3.svg medium 3 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Medium 3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Medium Bangs 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/medium bangs 2.svg medium bangs 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Medium Bangs 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Medium Bangs 3",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/medium bangs 3.svg medium bangs 3 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Medium Bangs 3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Medium Bangs",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/medium bangs.svg medium bangs mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Medium Bangs.svg"
        ),
    },
    OpenPeepAsset {
        name: "Medium Straight",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/medium straight.svg medium straight mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Medium Straight.svg"
        ),
    },
    OpenPeepAsset {
        name: "Mohawk 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/mohawk 2.svg mohawk 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Mohawk 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Mohawk",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/mohawk.svg mohawk mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Mohawk.svg"),
    },
    OpenPeepAsset {
        name: "No Hair 1",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/no hair 1.svg no hair 1 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/No Hair 1.svg"
        ),
    },
    OpenPeepAsset {
        name: "No Hair 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/no hair 2.svg no hair 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/No Hair 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "No Hair 3",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/no hair 3.svg no hair 3 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/No Hair 3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pomp",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/pomp.svg pomp mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Pomp.svg"),
    },
    OpenPeepAsset {
        name: "Shaved 1",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/shaved 1.svg shaved 1 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Shaved 1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Shaved 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/shaved 2.svg shaved 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Shaved 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Shaved 3",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/shaved 3.svg shaved 3 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Shaved 3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Short 1",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/short 1.svg short 1 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Short 1.svg"),
    },
    OpenPeepAsset {
        name: "Short 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/short 2.svg short 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Short 2.svg"),
    },
    OpenPeepAsset {
        name: "Short 3",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/short 3.svg short 3 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Short 3.svg"),
    },
    OpenPeepAsset {
        name: "Short 4",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/short 4.svg short 4 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Short 4.svg"),
    },
    OpenPeepAsset {
        name: "Short 5",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/short 5.svg short 5 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Short 5.svg"),
    },
    OpenPeepAsset {
        name: "Turban",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/turban.svg turban mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Turban.svg"),
    },
    OpenPeepAsset {
        name: "Twists 2",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/twists 2.svg twists 2 mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Twists 2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Twists",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/twists.svg twists mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/Twists.svg"),
    },
    OpenPeepAsset {
        name: "Hat-beanie",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/hat-beanie.svg hat-beanie mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/hat-beanie.svg"
        ),
    },
    OpenPeepAsset {
        name: "Hat-hip",
        category: "Mix and match · Head",
        search: "flat_assets/separate_atoms/head/hat-hip.svg hat-hip mix and match · head",
        kind: OpenPeepKind::Parts,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Separate_Atoms/head/hat-hip.svg"),
    },
    OpenPeepAsset {
        name: "Bike",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/bike.svg bike mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/bike.svg"
        ),
    },
    OpenPeepAsset {
        name: "Closed Legs-1",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/closed_legs-1.svg closed legs-1 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/closed_legs-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Closed Legs-2",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/closed_legs-2.svg closed legs-2 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/closed_legs-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Crossed Legs",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/crossed_legs.svg crossed legs mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/crossed_legs.svg"
        ),
    },
    OpenPeepAsset {
        name: "Hands Back-1",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/hands_back-1.svg hands back-1 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/hands_back-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Hands Back-2",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/hands_back-2.svg hands back-2 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/hands_back-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Mid-1",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/mid-1.svg mid-1 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/mid-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Mid-2",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/mid-2.svg mid-2 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/mid-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "One Leg Up-1",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/one_leg_up-1.svg one leg up-1 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/one_leg_up-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "One Leg Up-2",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/one_leg_up-2.svg one leg up-2 mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/one_leg_up-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Wheelchair",
        category: "Mix and match · Pose / Sitting",
        search: "flat_assets/separate_atoms/pose/sitting/wheelchair.svg wheelchair mix and match · pose / sitting",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/sitting/wheelchair.svg"
        ),
    },
    OpenPeepAsset {
        name: "Blazer-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/blazer-1.svg blazer-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/blazer-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Blazer-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/blazer-2.svg blazer-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/blazer-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Blazer-3",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/blazer-3.svg blazer-3 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/blazer-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Blazer-4",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/blazer-4.svg blazer-4 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/blazer-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Crossed Arms-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/crossed_arms-1.svg crossed arms-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/crossed_arms-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Crossed Arms-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/crossed_arms-2.svg crossed arms-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/crossed_arms-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Easing-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/easing-1.svg easing-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/easing-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Easing-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/easing-2.svg easing-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/easing-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pointing Finger-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/pointing_finger-1.svg pointing finger-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/pointing_finger-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pointing Finger-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/pointing_finger-2.svg pointing finger-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/pointing_finger-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Polka Dots",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/polka_dots.svg polka dots mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/polka_dots.svg"
        ),
    },
    OpenPeepAsset {
        name: "Resting-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/resting-1.svg resting-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/resting-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Resting-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/resting-2.svg resting-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/resting-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Robot Dance-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/robot_dance-1.svg robot dance-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/robot_dance-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Robot Dance-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/robot_dance-2.svg robot dance-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/robot_dance-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Robot Dance-3",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/robot_dance-3.svg robot dance-3 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/robot_dance-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Shirt-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/shirt-1.svg shirt-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/shirt-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Shirt-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/shirt-2.svg shirt-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/shirt-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Shirt-3",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/shirt-3.svg shirt-3 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/shirt-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Shirt-4",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/shirt-4.svg shirt-4 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/shirt-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Walking-1",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/walking-1.svg walking-1 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/walking-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Walking-2",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/walking-2.svg walking-2 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/walking-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Walking-3",
        category: "Mix and match · Pose / Standing",
        search: "flat_assets/separate_atoms/pose/standing/walking-3.svg walking-3 mix and match · pose / standing",
        kind: OpenPeepKind::Parts,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Separate_Atoms/pose/standing/walking-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-1",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-1.svg peep-1 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-1.svg"),
    },
    OpenPeepAsset {
        name: "Peep-10",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-10.svg peep-10 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-10.svg"),
    },
    OpenPeepAsset {
        name: "Peep-100",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-100.svg peep-100 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-100.svg"),
    },
    OpenPeepAsset {
        name: "Peep-101",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-101.svg peep-101 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-101.svg"),
    },
    OpenPeepAsset {
        name: "Peep-102",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-102.svg peep-102 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-102.svg"),
    },
    OpenPeepAsset {
        name: "Peep-103",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-103.svg peep-103 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-103.svg"),
    },
    OpenPeepAsset {
        name: "Peep-104",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-104.svg peep-104 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-104.svg"),
    },
    OpenPeepAsset {
        name: "Peep-105",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-105.svg peep-105 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-105.svg"),
    },
    OpenPeepAsset {
        name: "Peep-11",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-11.svg peep-11 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-11.svg"),
    },
    OpenPeepAsset {
        name: "Peep-12",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-12.svg peep-12 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-12.svg"),
    },
    OpenPeepAsset {
        name: "Peep-13",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-13.svg peep-13 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-13.svg"),
    },
    OpenPeepAsset {
        name: "Peep-14",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-14.svg peep-14 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-14.svg"),
    },
    OpenPeepAsset {
        name: "Peep-15",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-15.svg peep-15 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-15.svg"),
    },
    OpenPeepAsset {
        name: "Peep-16",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-16.svg peep-16 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-16.svg"),
    },
    OpenPeepAsset {
        name: "Peep-17",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-17.svg peep-17 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-17.svg"),
    },
    OpenPeepAsset {
        name: "Peep-18",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-18.svg peep-18 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-18.svg"),
    },
    OpenPeepAsset {
        name: "Peep-19",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-19.svg peep-19 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-19.svg"),
    },
    OpenPeepAsset {
        name: "Peep-2",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-2.svg peep-2 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-2.svg"),
    },
    OpenPeepAsset {
        name: "Peep-20",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-20.svg peep-20 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-20.svg"),
    },
    OpenPeepAsset {
        name: "Peep-21",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-21.svg peep-21 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-21.svg"),
    },
    OpenPeepAsset {
        name: "Peep-22",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-22.svg peep-22 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-22.svg"),
    },
    OpenPeepAsset {
        name: "Peep-23",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-23.svg peep-23 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-23.svg"),
    },
    OpenPeepAsset {
        name: "Peep-24",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-24.svg peep-24 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-24.svg"),
    },
    OpenPeepAsset {
        name: "Peep-25",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-25.svg peep-25 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-25.svg"),
    },
    OpenPeepAsset {
        name: "Peep-26",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-26.svg peep-26 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-26.svg"),
    },
    OpenPeepAsset {
        name: "Peep-27",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-27.svg peep-27 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-27.svg"),
    },
    OpenPeepAsset {
        name: "Peep-28",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-28.svg peep-28 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-28.svg"),
    },
    OpenPeepAsset {
        name: "Peep-29",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-29.svg peep-29 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-29.svg"),
    },
    OpenPeepAsset {
        name: "Peep-3",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-3.svg peep-3 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-3.svg"),
    },
    OpenPeepAsset {
        name: "Peep-30",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-30.svg peep-30 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-30.svg"),
    },
    OpenPeepAsset {
        name: "Peep-31",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-31.svg peep-31 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-31.svg"),
    },
    OpenPeepAsset {
        name: "Peep-32",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-32.svg peep-32 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-32.svg"),
    },
    OpenPeepAsset {
        name: "Peep-33",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-33.svg peep-33 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-33.svg"),
    },
    OpenPeepAsset {
        name: "Peep-34",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-34.svg peep-34 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-34.svg"),
    },
    OpenPeepAsset {
        name: "Peep-35",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-35.svg peep-35 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-35.svg"),
    },
    OpenPeepAsset {
        name: "Peep-36",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-36.svg peep-36 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-36.svg"),
    },
    OpenPeepAsset {
        name: "Peep-37",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-37.svg peep-37 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-37.svg"),
    },
    OpenPeepAsset {
        name: "Peep-38",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-38.svg peep-38 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-38.svg"),
    },
    OpenPeepAsset {
        name: "Peep-39",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-39.svg peep-39 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-39.svg"),
    },
    OpenPeepAsset {
        name: "Peep-4",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-4.svg peep-4 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-4.svg"),
    },
    OpenPeepAsset {
        name: "Peep-40",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-40.svg peep-40 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-40.svg"),
    },
    OpenPeepAsset {
        name: "Peep-41",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-41.svg peep-41 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-41.svg"),
    },
    OpenPeepAsset {
        name: "Peep-42",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-42.svg peep-42 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-42.svg"),
    },
    OpenPeepAsset {
        name: "Peep-43",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-43.svg peep-43 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-43.svg"),
    },
    OpenPeepAsset {
        name: "Peep-44",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-44.svg peep-44 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-44.svg"),
    },
    OpenPeepAsset {
        name: "Peep-45",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-45.svg peep-45 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-45.svg"),
    },
    OpenPeepAsset {
        name: "Peep-46",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-46.svg peep-46 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-46.svg"),
    },
    OpenPeepAsset {
        name: "Peep-47",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-47.svg peep-47 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-47.svg"),
    },
    OpenPeepAsset {
        name: "Peep-48",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-48.svg peep-48 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-48.svg"),
    },
    OpenPeepAsset {
        name: "Peep-49",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-49.svg peep-49 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-49.svg"),
    },
    OpenPeepAsset {
        name: "Peep-5",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-5.svg peep-5 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-5.svg"),
    },
    OpenPeepAsset {
        name: "Peep-50",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-50.svg peep-50 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-50.svg"),
    },
    OpenPeepAsset {
        name: "Peep-51",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-51.svg peep-51 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-51.svg"),
    },
    OpenPeepAsset {
        name: "Peep-52",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-52.svg peep-52 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-52.svg"),
    },
    OpenPeepAsset {
        name: "Peep-53",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-53.svg peep-53 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-53.svg"),
    },
    OpenPeepAsset {
        name: "Peep-54",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-54.svg peep-54 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-54.svg"),
    },
    OpenPeepAsset {
        name: "Peep-55",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-55.svg peep-55 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-55.svg"),
    },
    OpenPeepAsset {
        name: "Peep-56",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-56.svg peep-56 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-56.svg"),
    },
    OpenPeepAsset {
        name: "Peep-57",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-57.svg peep-57 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-57.svg"),
    },
    OpenPeepAsset {
        name: "Peep-58",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-58.svg peep-58 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-58.svg"),
    },
    OpenPeepAsset {
        name: "Peep-59",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-59.svg peep-59 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-59.svg"),
    },
    OpenPeepAsset {
        name: "Peep-6",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-6.svg peep-6 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-6.svg"),
    },
    OpenPeepAsset {
        name: "Peep-60",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-60.svg peep-60 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-60.svg"),
    },
    OpenPeepAsset {
        name: "Peep-61",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-61.svg peep-61 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-61.svg"),
    },
    OpenPeepAsset {
        name: "Peep-62",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-62.svg peep-62 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-62.svg"),
    },
    OpenPeepAsset {
        name: "Peep-63",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-63.svg peep-63 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-63.svg"),
    },
    OpenPeepAsset {
        name: "Peep-64",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-64.svg peep-64 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-64.svg"),
    },
    OpenPeepAsset {
        name: "Peep-65",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-65.svg peep-65 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-65.svg"),
    },
    OpenPeepAsset {
        name: "Peep-66",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-66.svg peep-66 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-66.svg"),
    },
    OpenPeepAsset {
        name: "Peep-67",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-67.svg peep-67 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-67.svg"),
    },
    OpenPeepAsset {
        name: "Peep-68",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-68.svg peep-68 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-68.svg"),
    },
    OpenPeepAsset {
        name: "Peep-69",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-69.svg peep-69 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-69.svg"),
    },
    OpenPeepAsset {
        name: "Peep-7",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-7.svg peep-7 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-7.svg"),
    },
    OpenPeepAsset {
        name: "Peep-70",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-70.svg peep-70 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-70.svg"),
    },
    OpenPeepAsset {
        name: "Peep-71",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-71.svg peep-71 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-71.svg"),
    },
    OpenPeepAsset {
        name: "Peep-72",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-72.svg peep-72 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-72.svg"),
    },
    OpenPeepAsset {
        name: "Peep-73",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-73.svg peep-73 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-73.svg"),
    },
    OpenPeepAsset {
        name: "Peep-74",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-74.svg peep-74 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-74.svg"),
    },
    OpenPeepAsset {
        name: "Peep-75",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-75.svg peep-75 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-75.svg"),
    },
    OpenPeepAsset {
        name: "Peep-76",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-76.svg peep-76 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-76.svg"),
    },
    OpenPeepAsset {
        name: "Peep-77",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-77.svg peep-77 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-77.svg"),
    },
    OpenPeepAsset {
        name: "Peep-78",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-78.svg peep-78 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-78.svg"),
    },
    OpenPeepAsset {
        name: "Peep-79",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-79.svg peep-79 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-79.svg"),
    },
    OpenPeepAsset {
        name: "Peep-8",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-8.svg peep-8 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-8.svg"),
    },
    OpenPeepAsset {
        name: "Peep-80",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-80.svg peep-80 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-80.svg"),
    },
    OpenPeepAsset {
        name: "Peep-81",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-81.svg peep-81 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-81.svg"),
    },
    OpenPeepAsset {
        name: "Peep-82",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-82.svg peep-82 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-82.svg"),
    },
    OpenPeepAsset {
        name: "Peep-83",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-83.svg peep-83 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-83.svg"),
    },
    OpenPeepAsset {
        name: "Peep-84",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-84.svg peep-84 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-84.svg"),
    },
    OpenPeepAsset {
        name: "Peep-85",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-85.svg peep-85 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-85.svg"),
    },
    OpenPeepAsset {
        name: "Peep-86",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-86.svg peep-86 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-86.svg"),
    },
    OpenPeepAsset {
        name: "Peep-87",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-87.svg peep-87 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-87.svg"),
    },
    OpenPeepAsset {
        name: "Peep-88",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-88.svg peep-88 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-88.svg"),
    },
    OpenPeepAsset {
        name: "Peep-89",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-89.svg peep-89 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-89.svg"),
    },
    OpenPeepAsset {
        name: "Peep-9",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-9.svg peep-9 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-9.svg"),
    },
    OpenPeepAsset {
        name: "Peep-90",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-90.svg peep-90 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-90.svg"),
    },
    OpenPeepAsset {
        name: "Peep-91",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-91.svg peep-91 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-91.svg"),
    },
    OpenPeepAsset {
        name: "Peep-92",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-92.svg peep-92 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-92.svg"),
    },
    OpenPeepAsset {
        name: "Peep-93",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-93.svg peep-93 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-93.svg"),
    },
    OpenPeepAsset {
        name: "Peep-94",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-94.svg peep-94 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-94.svg"),
    },
    OpenPeepAsset {
        name: "Peep-95",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-95.svg peep-95 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-95.svg"),
    },
    OpenPeepAsset {
        name: "Peep-96",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-96.svg peep-96 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-96.svg"),
    },
    OpenPeepAsset {
        name: "Peep-97",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-97.svg peep-97 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-97.svg"),
    },
    OpenPeepAsset {
        name: "Peep-98",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-98.svg peep-98 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-98.svg"),
    },
    OpenPeepAsset {
        name: "Peep-99",
        category: "Ready-made · Bust",
        search: "flat_assets/templates/bust/peep-99.svg peep-99 ready-made · bust",
        kind: OpenPeepKind::People,
        svg: include_str!("../../../assets/open-peeps/Flat_Assets/Templates/Bust/peep-99.svg"),
    },
    OpenPeepAsset {
        name: "Peep-sitting-1",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-1.svg peep-sitting-1 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-10",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-10.svg peep-sitting-10 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-10.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-11",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-11.svg peep-sitting-11 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-11.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-12",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-12.svg peep-sitting-12 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-12.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-13",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-13.svg peep-sitting-13 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-13.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-14",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-14.svg peep-sitting-14 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-14.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-15",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-15.svg peep-sitting-15 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-15.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-16",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-16.svg peep-sitting-16 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-16.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-17",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-17.svg peep-sitting-17 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-17.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-18",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-18.svg peep-sitting-18 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-18.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-2",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-2.svg peep-sitting-2 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-3",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-3.svg peep-sitting-3 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-4",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-4.svg peep-sitting-4 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-5",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-5.svg peep-sitting-5 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-5.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-6",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-6.svg peep-sitting-6 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-6.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-7",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-7.svg peep-sitting-7 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-7.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-8",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-8.svg peep-sitting-8 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-8.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-sitting-9",
        category: "Ready-made · Sitting",
        search: "flat_assets/templates/sitting/peep-sitting-9.svg peep-sitting-9 ready-made · sitting",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Sitting/peep-sitting-9.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-1",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-1.svg peep-standing-1 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-10",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-10.svg peep-standing-10 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-10.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-11",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-11.svg peep-standing-11 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-11.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-12",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-12.svg peep-standing-12 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-12.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-13",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-13.svg peep-standing-13 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-13.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-14",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-14.svg peep-standing-14 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-14.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-15",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-15.svg peep-standing-15 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-15.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-16",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-16.svg peep-standing-16 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-16.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-17",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-17.svg peep-standing-17 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-17.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-18",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-18.svg peep-standing-18 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-18.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-19",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-19.svg peep-standing-19 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-19.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-2",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-2.svg peep-standing-2 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-20",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-20.svg peep-standing-20 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-20.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-21",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-21.svg peep-standing-21 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-21.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-22",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-22.svg peep-standing-22 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-22.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-23",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-23.svg peep-standing-23 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-23.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-24",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-24.svg peep-standing-24 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-24.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-25",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-25.svg peep-standing-25 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-25.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-26",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-26.svg peep-standing-26 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-26.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-27",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-27.svg peep-standing-27 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-27.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-28",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-28.svg peep-standing-28 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-28.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-29",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-29.svg peep-standing-29 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-29.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-3",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-3.svg peep-standing-3 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-30",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-30.svg peep-standing-30 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-30.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-4",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-4.svg peep-standing-4 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-5",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-5.svg peep-standing-5 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-5.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-6",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-6.svg peep-standing-6 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-6.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-7",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-7.svg peep-standing-7 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-7.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-8",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-8.svg peep-standing-8 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-8.svg"
        ),
    },
    OpenPeepAsset {
        name: "Peep-standing-9",
        category: "Ready-made · Standing",
        search: "flat_assets/templates/standing/peep-standing-9.svg peep-standing-9 ready-made · standing",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/Standing/peep-standing-9.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-1",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-1.svg bust-mask-1 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-10",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-10.svg bust-mask-10 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-10.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-11",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-11.svg bust-mask-11 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-11.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-12",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-12.svg bust-mask-12 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-12.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-13",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-13.svg bust-mask-13 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-13.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-14",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-14.svg bust-mask-14 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-14.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-15",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-15.svg bust-mask-15 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-15.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-16",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-16.svg bust-mask-16 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-16.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-2",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-2.svg bust-mask-2 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-3",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-3.svg bust-mask-3 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-4",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-4.svg bust-mask-4 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-5",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-5.svg bust-mask-5 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-5.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-6",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-6.svg bust-mask-6 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-6.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-7",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-7.svg bust-mask-7 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-7.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-8",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-8.svg bust-mask-8 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-8.svg"
        ),
    },
    OpenPeepAsset {
        name: "Bust-mask-9",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/bust-mask-9.svg bust-mask-9 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/bust-mask-9.svg"
        ),
    },
    OpenPeepAsset {
        name: "Doc-nurse-1",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/doc-nurse-1.svg doc-nurse-1 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/doc-nurse-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Doc-nurse-2",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/doc-nurse-2.svg doc-nurse-2 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/doc-nurse-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Doc-nurse-3",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/doc-nurse-3.svg doc-nurse-3 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/doc-nurse-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Doc-nurse-4",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/doc-nurse-4.svg doc-nurse-4 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/doc-nurse-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Doc-nurse-5",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/doc-nurse-5.svg doc-nurse-5 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/doc-nurse-5.svg"
        ),
    },
    OpenPeepAsset {
        name: "Doc-nurse-6",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/doc-nurse-6.svg doc-nurse-6 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/doc-nurse-6.svg"
        ),
    },
    OpenPeepAsset {
        name: "Doc-nurse-7",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/doc-nurse-7.svg doc-nurse-7 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/doc-nurse-7.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-1",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-1.svg pose-mask-1 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-2",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-2.svg pose-mask-2 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-3",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-3.svg pose-mask-3 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-4",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-4.svg pose-mask-4 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-5",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-5.svg pose-mask-5 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-5.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-6",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-6.svg pose-mask-6 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-6.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-7",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-7.svg pose-mask-7 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-7.svg"
        ),
    },
    OpenPeepAsset {
        name: "Pose-mask-8",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/pose-mask-8.svg pose-mask-8 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/pose-mask-8.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sit-mask-1",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/sit-mask-1.svg sit-mask-1 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/sit-mask-1.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sit-mask-2",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/sit-mask-2.svg sit-mask-2 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/sit-mask-2.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sit-mask-3",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/sit-mask-3.svg sit-mask-3 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/sit-mask-3.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sit-mask-4",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/sit-mask-4.svg sit-mask-4 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/sit-mask-4.svg"
        ),
    },
    OpenPeepAsset {
        name: "Sit-mask-5",
        category: "Ready-made · Covid-19 / Svg",
        search: "flat_assets/templates/covid-19/svg/sit-mask-5.svg sit-mask-5 ready-made · covid-19 / svg",
        kind: OpenPeepKind::People,
        svg: include_str!(
            "../../../assets/open-peeps/Flat_Assets/Templates/covid-19/SVG/sit-mask-5.svg"
        ),
    },
];

pub(crate) fn title_image_png(image: &TitleImage, max_dimension: u32) -> Result<Vec<u8>, String> {
    if let Some(svg) = &image.svg {
        return scrupulous_switcher::svg::render_svg_to_png(svg.as_bytes(), max_dimension)
            .map_err(|error| error.to_string());
    }
    if image.png.is_empty() {
        return Err("The title-page image does not contain PNG or SVG data".into());
    }
    Ok(image.png.clone())
}
