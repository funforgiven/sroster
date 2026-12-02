use crate::{items::{EquipmentStat, ItemGender, ItemRace}, locale::Locale};

pub(super) struct Labels {
    pub unknown_item: &'static str,
    pub kind: &'static str,
    pub model: &'static str,
    pub quantity: &'static str,
    pub enhancement: &'static str,
    pub durability: &'static str,
    pub item_level: &'static str,
    pub degree: &'static str,
    pub race: &'static str,
    pub gender: &'static str,
    pub required_level: &'static str,
    pub required_mastery: &'static str,
    pub max_stack: &'static str,
    pub cash_item: &'static str,
    pub rarity: &'static str,
    pub blue_options: &'static str,
    pub gold_per_item: &'static str,
    pub total_gold: &'static str,
    pub drop: &'static str,
    pub character: &'static str,
    pub yes: &'static str,
    pub no: &'static str,
    pub rare: &'static str,
    pub standard: &'static str,
    pub weapons: &'static str,
    pub armor: &'static str,
    pub shields: &'static str,
    pub accessories: &'static str,
    pub other: &'static str,
}

impl Labels {
    pub fn category<'a>(&self, category: &'a str) -> &'a str {
        match category {
            "weapons" => self.weapons,
            "armor" => self.armor,
            "shields" => self.shields,
            "accessories" => self.accessories,
            "other" => self.other,
            _ => category,
        }
    }
}

pub(super) fn labels(locale: Locale) -> Labels {
    match locale {
        Locale::En => Labels {
            unknown_item: "Unknown item", kind: "Type", model: "Model", quantity: "Quantity",
            enhancement: "Enhancement", durability: "Durability", item_level: "Item level",
            degree: "Degree", race: "Race", gender: "Gender", required_level: "Required level", required_mastery: "Required mastery",
            max_stack: "Max stack", cash_item: "Cash item", rarity: "Rarity", gold_per_item: "Gold per item",
            total_gold: "Total gold", blue_options: "Blue attributes",
            drop: "Drop", character: "Character", yes: "Yes", no: "No", rare: "Rare", standard: "Standard",
            weapons: "Weapons", armor: "Armor", shields: "Shields", accessories: "Accessories", other: "Other",
        },
        Locale::Tr => Labels {
            unknown_item: "Bilinmeyen eşya", kind: "Tür", model: "Model", quantity: "Miktar",
            enhancement: "Güçlendirme", durability: "Dayanıklılık", item_level: "Eşya seviyesi",
            degree: "Derece", race: "Irk", gender: "Cinsiyet", required_level: "Gerekli seviye", required_mastery: "Gerekli ustalık",
            max_stack: "Yığın sınırı", cash_item: "Mağaza eşyası", rarity: "Nadirlik", gold_per_item: "Eşya başına altın",
            total_gold: "Toplam altın", blue_options: "Mavi özellikler",
            drop: "Düşen eşya", character: "Karakter", yes: "Evet", no: "Hayır", rare: "Nadir", standard: "Normal",
            weapons: "Silahlar", armor: "Zırhlar", shields: "Kalkanlar", accessories: "Aksesuarlar", other: "Diğer",
        },
        Locale::De => Labels {
            unknown_item: "Unbekannter Gegenstand", kind: "Art", model: "Modell", quantity: "Menge",
            enhancement: "Verstärkung", durability: "Haltbarkeit", item_level: "Gegenstandsstufe",
            degree: "Grad", race: "Volk", gender: "Geschlecht", required_level: "Erforderliche Stufe", required_mastery: "Erforderliche Meisterschaft",
            max_stack: "Maximale Stapelgröße", cash_item: "Shopgegenstand", rarity: "Seltenheit", gold_per_item: "Gold pro Gegenstand",
            total_gold: "Gold gesamt", blue_options: "Blaue Attribute",
            drop: "Beute", character: "Charakter", yes: "Ja", no: "Nein", rare: "Selten", standard: "Standard",
            weapons: "Waffen", armor: "Rüstungen", shields: "Schilde", accessories: "Schmuck", other: "Sonstiges",
        },
        Locale::Es => Labels {
            unknown_item: "Objeto desconocido", kind: "Tipo", model: "Modelo", quantity: "Cantidad",
            enhancement: "Mejora", durability: "Durabilidad", item_level: "Nivel del objeto",
            degree: "Grado", race: "Raza", gender: "Género", required_level: "Nivel requerido", required_mastery: "Maestría requerida",
            max_stack: "Tamaño máximo de la pila", cash_item: "Objeto de la tienda", rarity: "Rareza", gold_per_item: "Oro por objeto",
            total_gold: "Oro total", blue_options: "Atributos azules",
            drop: "Botín", character: "Personaje", yes: "Sí", no: "No", rare: "Raro", standard: "Normal",
            weapons: "Armas", armor: "Armaduras", shields: "Escudos", accessories: "Accesorios", other: "Otros",
        },
        Locale::PtBr => Labels {
            unknown_item: "Item desconhecido", kind: "Tipo", model: "Modelo", quantity: "Quantidade",
            enhancement: "Melhoria", durability: "Durabilidade", item_level: "Nível do item",
            degree: "Grau", race: "Raça", gender: "Gênero", required_level: "Nível exigido", required_mastery: "Maestria exigida",
            max_stack: "Pilha máxima", cash_item: "Item da loja", rarity: "Raridade", gold_per_item: "Ouro por item",
            total_gold: "Ouro total", blue_options: "Atributos azuis",
            drop: "Espólio", character: "Personagem", yes: "Sim", no: "Não", rare: "Raro", standard: "Comum",
            weapons: "Armas", armor: "Armaduras", shields: "Escudos", accessories: "Acessórios", other: "Outros",
        },
    }
}

pub(super) fn count(value: u64, locale: Locale) -> String {
    let digits = value.to_string();
    let minimum = if locale == Locale::Es { 5 } else { 4 };
    if digits.len() < minimum {
        return digits;
    }
    let separator = if locale == Locale::En { ',' } else { '.' };
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.bytes().enumerate() {
        if index != 0 && (digits.len() - index) % 3 == 0 {
            grouped.push(separator);
        }
        grouped.push(char::from(digit));
    }
    grouped
}

pub(super) fn item_race(race: ItemRace, locale: Locale) -> &'static str {
    equipment_translation(locale, match race {
        ItemRace::Chinese => ["Chinese", "Çinli", "Chinesisch", "China", "Chinesa"],
        ItemRace::European => ["European", "Avrupalı", "Europäisch", "Europea", "Europeia"],
    })
}

pub(super) fn item_gender(gender: ItemGender, locale: Locale) -> &'static str {
    equipment_translation(locale, match gender {
        ItemGender::Female => ["Female", "Kadın", "Weiblich", "Femenino", "Feminino"],
        ItemGender::Male => ["Male", "Erkek", "Männlich", "Masculino", "Masculino"],
    })
}

pub(super) fn base_stats(locale: Locale) -> &'static str {
    equipment_translation(locale, ["Base equipment stats", "Temel ekipman değerleri", "Ausrüstungsbasiswerte",
        "Estadísticas base del equipo", "Atributos base do equipamento"])
}

pub(super) fn stat_rolls(locale: Locale) -> &'static str {
    equipment_translation(locale, ["Rolled stat percentages", "Eşya özellik yüzdeleri", "Attributwürfe in Prozent",
        "Porcentajes de atributos", "Percentuais de atributos"])
}

pub(super) fn stat_values(locale: Locale) -> &'static str {
    equipment_translation(locale, ["Equipment stats", "Ekipman değerleri", "Ausrüstungswerte",
        "Estadísticas del equipo", "Atributos do equipamento"])
}

pub(super) fn equipment_stat(stat: EquipmentStat, locale: Locale) -> &'static str {
    use EquipmentStat::*;
    equipment_translation(locale, match stat {
        PhysicalAttack => ["Physical attack", "Fiziksel saldırı", "Physischer Angriff", "Ataque físico", "Ataque físico"],
        MagicalAttack => ["Magical attack", "Büyü saldırısı", "Magischer Angriff", "Ataque mágico", "Ataque mágico"],
        PhysicalDefense => ["Physical defense", "Fiziksel savunma", "Physische Verteidigung", "Defensa física", "Defesa física"],
        MagicalDefense => ["Magical defense", "Büyü savunması", "Magische Verteidigung", "Defensa mágica", "Defesa mágica"],
        PhysicalReinforcement => ["Physical reinforcement", "Fiziksel güçlendirme", "Physische Verstärkung", "Refuerzo físico", "Reforço físico"],
        MagicalReinforcement => ["Magical reinforcement", "Büyü güçlendirmesi", "Magische Verstärkung", "Refuerzo mágico", "Reforço mágico"],
        PhysicalAbsorption => ["Physical absorption", "Fiziksel soğurma", "Physische Absorption", "Absorción física", "Absorção física"],
        MagicalAbsorption => ["Magical absorption", "Büyü soğurması", "Magische Absorption", "Absorción mágica", "Absorção mágica"],
        AttackRate => ["Attack rate", "İsabet oranı", "Trefferrate", "Tasa de ataque", "Taxa de ataque"],
        ParryRate => ["Parry rate", "Savuşturma oranı", "Parierrate", "Tasa de parada", "Taxa de aparo"],
        BlockRate => ["Block rate", "Blok oranı", "Blockrate", "Tasa de bloqueo", "Taxa de bloqueio"],
        Critical => ["Critical", "Kritik", "Kritisch", "Crítico", "Crítico"],
        DurabilityCapacity => ["Durability capacity", "Azami dayanıklılık", "Maximale Haltbarkeit", "Durabilidad máxima", "Durabilidade máxima"],
        AttackDistance => ["Attack distance", "Saldırı mesafesi", "Angriffsreichweite", "Distancia de ataque", "Alcance de ataque"],
    })
}

fn equipment_translation(locale: Locale, text: [&'static str; 5]) -> &'static str {
    text[match locale { Locale::En => 0, Locale::Tr => 1, Locale::De => 2, Locale::Es => 3, Locale::PtBr => 4 }]
}
