//! Fenêtres de Palinc_Test à travers le contrôleur COTAP-I : lecture,
//! mouvements, réglages, calibration, sauvegarde et test d'un module.
//!
//! Règles communes à toute écriture durable (`Ecriture`) :
//! - recherche complète d'abord, et aucun module à une adresse plus haute :
//!   d'après d'autres projets, certaines commandes agissent aussi sur eux ;
//! - réglages et table sauvegardés dans un fichier, trames exactes montrées,
//!   puis confirmation, valable une fois et pour les mêmes champs ;
//! - relecture après chaque écriture, arrêt au premier écart, sans répéter.
//!
//! Trames lues dans Palinc_Test. Essayés sur le vrai tableau : type, adresse,
//! calibration guidée. Au simulateur seulement : n° de série, table calculée,
//! restauration.

use super::*;
use crate::calibration::{lire_sauvegarde, palettes, table_calculee};
use crate::modules_cotapi::{
    decrire_type as decrire_reglage, Ecriture, IMPULSION, LECTURES, LIRE_CALIBRATION, PAS, TOURNER, TYPE_LARGE, ZERO,
};
use crate::palinc::{adr_module, courant_rotation, entier, essai_position, positions_par_type, type_par_positions, Confirmation};
use crate::reparation::{lignes_ecritures, memes_reglages, texte_sauvegarde, Plan, Releve};

/// Test des positions : attente au plus par palette, pause pour regarder la
/// palette, et nombre d'écarts de suite qui arrête le test.
const DELAI_ARRIVEE: Duration = Duration::from_secs(12);
const ENTRE_LECTURES: Duration = Duration::from_millis(250);
const PAUSE_REGARD: Duration = Duration::from_secs(1);
const ECARTS_DE_SUITE: usize = 3;
/// Pause de Palinc_Test entre les trois palettes de la fenêtre 03.
const ENTRE_PAS: Duration = Duration::from_millis(400);

/// Écriture sauvegardée et montrée, en attente de confirmation.
#[derive(Clone, Debug)]
pub(super) struct Attente {
    action: Action,
    page: u8,
    champs: Champs,
    avant: Fiche,
    ecritures: Vec<Ecriture>,
    table: Vec<u16>,
    impulsions: Option<u16>,
    sauvegarde: Sauvegarde,
}

fn trois(a: u8) -> String {
    format!("{a:03}")
}

fn refus<T>(m: Msg) -> Result<T, Echec> {
    Err(Echec::Message(m))
}

/// Cavalier « Jumper Test » : le module répond à 000, comme dans Palinc_Test.
fn adresse_visee(champs: &Champs) -> Result<u8, Echec> {
    if champs.cavalier {
        return Ok(0);
    }
    adr_module(champs).map_err(Echec::Message)
}

fn maj_fiche(f: &Fiche) -> Maj {
    Maj {
        nouvelle_adresse: Some(f.adresse_lue.unwrap_or(f.adresse).to_string()),
        nb_positions: f.type_module.and_then(|t| positions_par_type(t & !TYPE_LARGE)),
        grand: f.type_module.map(|t| t & TYPE_LARGE != 0),
        serie: Some(f.serie_decimale()),
        position_essai: f.position.map(|p| p.to_string()),
        info_module: Some(f.message()),
        module: Some(f.ligne()),
        ..Maj::default()
    }
}

/// Table de calibration entière en trames : le préalable, puis chaque élément.
fn ecritures_table(adresse: u8, table: &[u16]) -> Vec<Ecriture> {
    let elements = (0u8..).zip(table).map(|(n, &valeur)| Ecriture::Element { adresse, n, valeur });
    std::iter::once(Ecriture::OuvrirTable { adresse }).chain(elements).collect()
}

impl Fil {
    /// Assistant à travers le COTAP-I. Un refus ou un écart s'affiche dans la
    /// vue ; une panne du port remonte.
    pub(super) fn palinc_cotapi(&mut self, action: Action, champs: &Champs) -> Result<Resultat, Echec> {
        if !champs.confirme {
            self.attente = None;
        }
        self.assistant.message = None;
        let maj = match self.agir(action, champs) {
            Ok(maj) => maj,
            Err(Echec::Message(m)) => {
                self.noter(m.clone(), Niveau::Erreur);
                self.assistant.message = Some(m);
                Maj::default()
            }
            Err(e) => return Err(e),
        };
        Ok(Resultat::Palinc { assistant: self.assistant.clone(), maj: Box::new(maj) })
    }

    fn agir(&mut self, action: Action, champs: &Champs) -> Result<Maj, Echec> {
        match action {
            Action::Lire => {
                let avant = self.lire_ou_dire(adresse_visee(champs)?)?;
                self.noter(avant.message(), Niveau::Ok);
                let maj = maj_fiche(&avant);
                self.lu = Some(avant);
                Ok(maj)
            }
            Action::Aller => {
                let (_, pos) = essai_position(champs).map_err(Echec::Message)?;
                let a = adresse_visee(champs)?;
                let recu = self.modules_cotapi()?.aller(a, pos)?;
                self.journal(msg!("assistant.aller", adresse = trois(a), position = pos.to_string()), Niveau::Ok);
                self.montrer_recu(&recu);
                Ok(Maj::default())
            }
            Action::Pas | Action::Zero | Action::Tourner | Action::Pulse1 | Action::Pulse2 => {
                self.bouger(action, champs)?;
                Ok(Maj::default())
            }
            Action::Suivant => match self.assistant.page {
                1 => self.suivant_01(champs),
                2 => self.suivant_02(champs),
                3 if self.assistant.calib_demarree => {
                    self.assistant.pulses1 = 0;
                    self.assistant.aller_page(4);
                    Ok(Maj::default())
                }
                3 => self.suivant_03(champs),
                4 if !self.assistant.calib_validee => self.suivant_04(champs),
                _ => Ok(Maj::default()),
            },
            Action::Demarrer | Action::Precedent | Action::Redemarrer | Action::Protocoler | Action::NePasProtocoler => {
                let partage = Arc::clone(&self.partage);
                let consigner = |m: Msg, n: Niveau| partage.journal(m, n);
                let ctx = Contexte { consigner: &consigner, chemin_protocole: &self.cfg.chemin_protocole, quand: (self.cfg.heure)() };
                Ok(self.assistant.executer(action, champs, None, &ctx)?)
            }
            Action::Reparer => self.reparer(champs),
            Action::Sauvegarder => self.sauvegarder_seul(champs),
            Action::Restaurer | Action::TableCalculee => self.ecrire_calibration(action, champs),
            Action::Tester => self.tester(champs),
            Action::LireBrut => self.lire_brut(champs),
        }
    }

    // ----------------------------------------------------------- lectures
    fn montrer_recu(&self, recu: &[u8]) {
        if !recu.is_empty() {
            self.journal(msg!("octets.hexa", octets = hexa(recu)), Niveau::Info);
        }
    }

    fn lire_ou_dire(&mut self, a: u8) -> Result<Fiche, Echec> {
        match self.modules_cotapi()?.lire_module(a)? {
            Ok(f) => Ok(f),
            Err(r) => refus(r.probleme(a).unwrap_or(msg!("reparer.illisible", adresse = trois(a)))),
        }
    }

    /// Une lecture de Palinc_Test à l'unité : octets bruts, pour le diagnostic.
    fn lire_brut(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let a = adresse_visee(champs)?;
        let commande = u8::from_str_radix(champs.commande.trim(), 16).ok().filter(|c| LECTURES.contains(c));
        let Some(commande) = commande else { return refus(msg!("programmer.lecture_inconnue", recu = champs.commande.trim())) };
        let mut trame = vec![commande, a];
        if commande == LIRE_CALIBRATION {
            let n = entier(&champs.element, msg!("programmer.champ.element")).map_err(Echec::Message)?;
            match u8::try_from(n) {
                Ok(n) if n < 80 => trame.push(n),
                _ => return refus(msg!("programmer.element_hors_plage", element = n.to_string())),
            }
        }
        let m = match self.modules_cotapi()?.question(&trame)? {
            Reponse::Octets(o) => {
                let valeur = o.iter().fold(0u64, |v, &b| (v << 8) | u64::from(b)).to_string();
                msg!("programmer.brut", trame = hexa(&[&[0xFF], &trame[..]].concat()), octets = hexa(&o), valeur = valeur)
            }
            r => return refus(r.probleme(a).unwrap_or(msg!("reparer.illisible", adresse = trois(a)))),
        };
        self.noter(m.clone(), Niveau::Ok);
        Ok(Maj { info_module: Some(m), ..Maj::default() })
    }

    // ----------------------------------------------------------- mouvements
    fn bouger(&mut self, action: Action, champs: &Champs) -> Result<(), Echec> {
        let a = adresse_visee(champs)?;
        let (commande, m) = match action {
            Action::Pas => (PAS, msg!("assistant.pas", adresse = trois(a))),
            Action::Zero => (ZERO, msg!("assistant.zero", adresse = trois(a))),
            Action::Tourner => (TOURNER, msg!("programmer.tourne", adresse = trois(a), limite = courant_rotation(champs.grand))),
            _ => (IMPULSION, msg!("programmer.impulsion", adresse = trois(a))),
        };
        let recu = self.modules_cotapi()?.bouger(commande, a)?;
        self.journal(m, Niveau::Ok);
        self.montrer_recu(&recu);
        match action {
            Action::Pulse1 => self.assistant.pulses1 += 1,
            Action::Pulse2 => self.assistant.pulses2 += 1,
            _ => {}
        }
        Ok(())
    }

    /// Passe par toutes les positions, une seconde sur chacune, et relit
    /// l'adresse de palette annoncée. Le module peut se croire juste avec une
    /// calibration fausse : le journal donne le texte à comparer à l'œil.
    fn tester(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let partage = Arc::clone(&self.partage);
        let a = adresse_visee(champs)?;
        let avant = self.lire_ou_dire(a)?;
        let Some(n) = avant.type_module.and_then(palettes) else {
            return refus(msg!("programmer.type_sans_palettes", adresse = trois(a), code = decrire_reglage(avant.type_module)));
        };
        let panneau = self.partage.panneau();
        let imprime = panneau.module(&champs.place);
        self.noter(msg!("programmer.test_debut", adresse = trois(a), nombre = n.to_string()), Niveau::Info);
        let (mut faites, mut ecarts, mut de_suite) = (0, 0, 0);
        for pos in 0..n {
            if partage.arret.load(Ordering::Acquire) || de_suite == ECARTS_DE_SUITE {
                break;
            }
            self.modules_cotapi()?.aller(a, pos)?;
            let fin = self.cfg.horloge.maintenant() + DELAI_ARRIVEE;
            let mut lue = None;
            while lue != Some(pos) && self.cfg.horloge.maintenant() < fin {
                let m = self.modules_cotapi()?;
                m.attendre(ENTRE_LECTURES);
                lue = m.lire_position(a)?.or(lue);
            }
            faites += 1;
            let texte = imprime.and_then(|c| c.texte(usize::from(pos))).unwrap_or("-").to_owned();
            if lue == Some(pos) {
                de_suite = 0;
                self.journal(msg!("programmer.test_juste", position = pos.to_string(), texte = texte), Niveau::Info);
                self.modules_cotapi()?.attendre(PAUSE_REGARD);
            } else {
                (ecarts, de_suite) = (ecarts + 1, de_suite + 1);
                let lue = lue.map_or("?".into(), |l| l.to_string());
                self.noter(msg!("programmer.test_ecart", position = pos.to_string(), lue = lue), Niveau::Alerte);
            }
        }
        self.modules_cotapi()?.aller(a, avant.position.unwrap_or(0))?;
        let bilan = msg!(
            "programmer.test_fin",
            adresse = trois(a),
            faites = faites.to_string(),
            nombre = n.to_string(),
            ecarts = ecarts.to_string(),
        );
        let complet = faites == u32::from(n) && ecarts == 0;
        self.noter(bilan.clone(), if complet { Niveau::Ok } else { Niveau::Alerte });
        Ok(Maj { info_module: Some(bilan), ..Maj::default() })
    }

    // ----------------------------------------------------------- sauvegarde
    fn relever(&mut self, a: u8, total: u8) -> Result<Releve, Echec> {
        self.journal(msg!("reparer.sauvegarde", adresse = trois(a)), Niveau::Info);
        let m = self.modules_cotapi()?;
        let (impulsions, win) = m.lire_reperes(a)?;
        Ok(Releve { impulsions, win, table: m.lire_calibration(a, total)? })
    }

    fn prefixe_sauvegarde(&self) -> &'static str {
        if self.cfg.fabrique.simulateur() {
            "sauvegarde-simulateur-module-"
        } else {
            "sauvegarde-module-"
        }
    }

    /// Valeurs du module et calibration dans un nouveau fichier, à côté de
    /// Palinc.log. Sans ce fichier, aucune écriture.
    fn enregistrer(&mut self, avant: &Fiche, total: u8, releve: &Releve, ecritures: &[Ecriture]) -> Result<Sauvegarde, Echec> {
        let cotapi = self.modules_cotapi()?.cotapi;
        let q = (self.cfg.heure)();
        let base = format!(
            "{}{:03}-{}-{:02}-{:02}-{:02}{:02}{:02}",
            self.prefixe_sauvegarde(), avant.adresse, q.annee, q.mois, q.jour, q.heure, q.minute, q.seconde,
        );
        let quand = format!("{} {}", q.date_courte(), q.heure_texte());
        let fiches = self.fiches.clone().unwrap_or_default();
        let texte = texte_sauvegarde(&quand, avant, cotapi, &fiches, releve, ecritures);
        // jamais par-dessus un fichier existant : -2, -3... dans la même seconde
        let mut chemin = self.cfg.chemin_protocole.with_file_name(format!("{base}.txt"));
        let mut n = 2;
        while chemin.exists() {
            chemin.set_file_name(format!("{base}-{n}.txt"));
            n += 1;
        }
        let ecrit = chemin.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| {
            let mut f = std::fs::OpenOptions::new().create_new(true).write(true).open(&chemin)?;
            f.write_all(texte.as_bytes())?;
            f.sync_all()
        });
        if let Err(e) = ecrit {
            let chemin = chemin.display().to_string();
            return refus(msg!("reparer.sauvegarde_impossible", chemin = chemin, erreur = e.to_string()));
        }
        let (lues, total) = (releve.table.iter().flatten().count(), usize::from(total));
        self.noter(
            msg!(
                "reparer.sauvegarde_faite",
                chemin = chemin.display().to_string(),
                lues = lues.to_string(),
                total = total.to_string(),
            ),
            if lues == total { Niveau::Ok } else { Niveau::Alerte },
        );
        Ok(Sauvegarde { chemin, lues, total })
    }

    /// Bouton « Sauvegarder » : lecture seule, pour n'importe quel module.
    fn sauvegarder_seul(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let avant = self.lire_ou_dire(adresse_visee(champs)?)?;
        // type inconnu : 80 éléments, la lecture s'arrête au silence
        let total = avant.type_module.and_then(palettes).unwrap_or(80);
        let releve = self.relever(avant.adresse, total)?;
        let s = self.enregistrer(&avant, total, &releve, &[])?;
        let info = msg!(
            "reparer.sauvegarde_faite",
            chemin = s.chemin.display().to_string(),
            lues = s.lues.to_string(),
            total = s.total.to_string(),
        );
        let maj = maj_fiche(&avant);
        self.lu = Some(avant);
        Ok(Maj { info_module: Some(info), ..maj })
    }

    /// Dernière sauvegarde entière du même module (type et n° de série) dont la
    /// table diffère de celle qu'il contient déjà.
    fn derniere_table(&self, avant: &Fiche, actuelle: &[Option<u16>]) -> Result<Option<(String, Vec<u16>)>, Echec> {
        let Some(dossier) = self.cfg.chemin_protocole.parent() else { return Ok(None) };
        let prefixe = self.prefixe_sauvegarde();
        let illisible = |e: io::Error| {
            Echec::Message(msg!("programmer.dossier_illisible", chemin = dossier.display().to_string(), erreur = e.to_string()))
        };
        let mut trouvees = Vec::new();
        for entree in std::fs::read_dir(dossier).map_err(illisible)? {
            let chemin = entree.map_err(illisible)?.path();
            let nom = chemin.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            // après l'adresse : la date, qui donne l'ordre
            let Some(date) = nom.strip_prefix(prefixe).and_then(|n| n.get(4..)).map(str::to_owned) else { continue };
            let Some(s) = lire_sauvegarde(&std::fs::read_to_string(&chemin).map_err(illisible)?) else { continue };
            let meme = Some(s.type_module) == avant.type_module && Some(&s.serie) == avant.serie.as_ref();
            if meme && !s.table.iter().map(|v| Some(*v)).eq(actuelle.iter().copied()) {
                trouvees.push((date, format!("{nom}.txt"), s.table));
            }
        }
        Ok(trouvees.into_iter().max_by(|a, b| a.0.cmp(&b.0)).map(|(_, nom, table)| (nom, table)))
    }

    // ----------------------------------------------------------- écritures
    /// Conditions communes, avant toute écriture durable.
    fn verifier_ecriture(&self, avant: &Fiche, champs: &Champs) -> Result<Vec<Fiche>, Echec> {
        let Some(fiches) = self.fiches.clone() else { return refus(msg!("reparer.recherche_dabord")) };
        let a = avant.adresse;
        let (Some(_), Some(lue), Some(_)) = (avant.type_module, avant.adresse_lue, &avant.serie) else {
            return refus(msg!("reparer.illisible", adresse = trois(a)));
        };
        if lue != a && !champs.cavalier {
            return refus(msg!("reparer.adresse_incoherente", adresse = trois(a), lue = trois(lue)));
        }
        if let Some(f) = fiches.iter().find(|f| f.adresse > a) {
            return refus(msg!("reparer.adresse_plus_haute", autre = trois(f.adresse), adresse = trois(a)));
        }
        Ok(fiches)
    }

    /// Aucun module ne doit répondre à l'adresse à écrire.
    fn verifier_place_libre(&mut self, adresse: u8) -> Result<(), Echec> {
        match self.modules_cotapi()?.lire_module(adresse)? {
            Err(Reponse::Rien | Reponse::AccuseSeul) => Ok(()),
            _ => refus(msg!("reparer.place_occupee", adresse = trois(adresse))),
        }
    }

    /// Ce qui a été confirmé (None : rien ne l'est encore). Ne sert qu'une
    /// fois : même étape, mêmes champs, même module que lors de la sauvegarde.
    fn reprendre(&mut self, action: Action, champs: &Champs, avant: &Fiche) -> Result<Option<Attente>, Echec> {
        let attente = self.attente.take();
        if !champs.confirme {
            return Ok(None);
        }
        let valable = |t: &Attente| {
            (t.action, t.page) == (action, self.assistant.page)
                && t.champs == *champs
                && t.avant.adresse == avant.adresse
                && memes_reglages(&t.avant, avant)
        };
        match attente.filter(valable) {
            Some(t) => Ok(Some(t)),
            None => refus(msg!("reparer.change", adresse = trois(avant.adresse))),
        }
    }

    /// Montre les trames et la sauvegarde ; rien n'est encore écrit.
    fn demander(&mut self, attente: Attente, note: Msg) -> Result<Maj, Echec> {
        let cotapi = self.modules_cotapi()?.cotapi;
        let (avant, s) = (&attente.avant, &attente.sauvegarde);
        let message = msg!(
            "programmer.confirmer.message",
            adresse = trois(avant.adresse),
            code = decrire_reglage(avant.type_module),
            serie = avant.serie_decimale(),
            ecritures = lignes_ecritures(&attente.ecritures, cotapi),
            note = note,
            chemin = s.chemin.display().to_string(),
            lues = s.lues.to_string(),
            total = s.total.to_string(),
        );
        self.attente = Some(attente);
        Ok(Maj { confirmer: Some(Confirmation { titre: msg!("reparer.confirmer.titre"), message }), ..Maj::default() })
    }

    /// Écrit type, n° de série et adresse, avec relecture après chacun, puis
    /// relit les autres modules. Avec le cavalier, le module répond toujours à
    /// 000 : la nouvelle adresse n'est vérifiée qu'à la fenêtre 02.
    fn ecrire_reglages(&mut self, avant: &Fiche, ecritures: &[Ecriture], cavalier: bool) -> Result<Fiche, Echec> {
        let a = avant.adresse;
        // les réglages changent : la recherche ne vaut plus, sauf si tout est relu
        let fiches = self.fiches.take().unwrap_or_default();
        self.lu = None;
        let (mut attendu, mut ou) = (avant.clone(), a);
        for &e in ecritures {
            self.noter(msg!("reparer.envoi", adresse = trois(a), trame = hexa(&e.trame())), Niveau::Alerte);
            let recu = self.modules_cotapi()?.ecrire(e)?;
            self.montrer_recu(&recu);
            match e {
                Ecriture::Type { valeur, .. } => attendu.type_module = Some(valeur),
                Ecriture::Serie { valeur, .. } => attendu.serie = Some(valeur.to_vec()),
                Ecriture::Adresse { nouvelle, .. } if cavalier => {
                    (attendu.adresse, attendu.adresse_lue) = (nouvelle, Some(nouvelle));
                    return Ok(attendu);
                }
                Ecriture::Adresse { nouvelle, .. } => (ou, attendu.adresse_lue) = (nouvelle, Some(nouvelle)),
                _ => {}
            }
            let lu = self.modules_cotapi()?.relire(ou)?;
            if lu.as_ref().is_some_and(|f| memes_reglages(f, &attendu)) {
                continue;
            }
            if let Some(f) = &lu {
                self.noter(f.message(), Niveau::Erreur);
            }
            return refus(match e {
                Ecriture::Type { valeur, .. } => msg!(
                    "reparer.type_refuse",
                    adresse = trois(a),
                    lu = decrire_reglage(lu.and_then(|f| f.type_module)),
                    attendu = decrire_reglage(Some(valeur)),
                ),
                Ecriture::Serie { .. } => msg!("programmer.serie_refusee", adresse = trois(a)),
                _ => msg!("reparer.adresse_refusee", adresse = trois(ou)),
            });
        }

        // Les autres modules n'ont pas dû bouger.
        let mut connus = Vec::new();
        let mut intacts = true;
        for f in fiches.into_iter().filter(|f| f.adresse != a) {
            let lu = self.modules_cotapi()?.relire(f.adresse)?;
            if !lu.as_ref().is_some_and(|l| memes_reglages(l, &f)) {
                intacts = false;
                let apres: Param = lu.map_or("?".into(), |l| l.message().into());
                self.noter(msg!("reparer.autre_change", avant = f.message(), apres = apres), Niveau::Erreur);
            }
            connus.push(f);
        }
        let Some(fiche) = self.modules_cotapi()?.relire(ou)? else {
            return refus(msg!("reparer.adresse_refusee", adresse = trois(ou)));
        };
        self.noter(fiche.message(), Niveau::Ok);
        if intacts {
            connus.push(fiche.clone());
            connus.sort_by_key(|f| f.adresse);
            self.fiches = Some(connus);
        }
        self.lu = Some(fiche.clone());
        Ok(fiche)
    }

    /// « Réparer le module » (règles et refus : reparation.rs) : type et
    /// adresse prévus sur le tableau de Sierre.
    fn reparer(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let a = adr_module(champs).map_err(Echec::Message)?;
        let Some(fiches) = self.fiches.clone() else { return refus(msg!("reparer.recherche_dabord")) };
        let avant = self.lire_ou_dire(a)?;
        let attente = self.reprendre(Action::Reparer, champs, &avant)?;
        let plan = Plan::preparer(&fiches, avant.clone(), &champs.place).map_err(Echec::Message)?;
        if plan.adresse != a {
            self.verifier_place_libre(plan.adresse)?;
        }
        let Some(attente) = attente else {
            // autant d'éléments que de palettes prévues à cette place
            let total = palettes(plan.type_module).unwrap_or(80);
            let releve = self.relever(a, total)?;
            let ecritures = plan.ecritures();
            let sauvegarde = self.enregistrer(&avant, total, &releve, &ecritures)?;
            let confirmer = Some(plan.confirmation(self.modules_cotapi()?.cotapi, &sauvegarde));
            self.attente = Some(self.attente(Action::Reparer, champs, avant, ecritures, &releve, sauvegarde));
            return Ok(Maj { confirmer, ..Maj::default() });
        };
        let fiche = self.ecrire_reglages(&avant, &attente.ecritures, false)?;
        let reussi = msg!(
            "reparer.reussi",
            module = plan.nom(),
            adresse = trois(plan.adresse),
            code = decrire_reglage(fiche.type_module),
        );
        self.noter(reussi.clone(), Niveau::Ok);
        Ok(Maj {
            adresse: Some(plan.adresse.to_string()),
            module_retire: (a != plan.adresse).then_some(a),
            info_module: Some(reussi),
            ..maj_fiche(&fiche)
        })
    }

    fn attente(
        &self,
        action: Action,
        champs: &Champs,
        avant: Fiche,
        ecritures: Vec<Ecriture>,
        releve: &Releve,
        sauvegarde: Sauvegarde,
    ) -> Attente {
        Attente {
            action,
            page: self.assistant.page,
            champs: Champs { confirme: true, ..champs.clone() },
            avant,
            ecritures,
            table: Vec::new(),
            impulsions: releve.impulsions,
            sauvegarde,
        }
    }

    // ----------------------------------------------------------- fenêtre 01
    /// [Suivant] de la fenêtre 01 : écrit seulement ce qui diffère du module
    /// (Palinc_Test réécrit toujours tout), puis le fait tourner.
    fn suivant_01(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let a = adresse_visee(champs)?;
        let avant = self.lire_ou_dire(a)?;
        // les cases viennent d'un autre module, ou n'ont jamais été lues
        if !self.lu.as_ref().is_some_and(|l| l.adresse == a && memes_reglages(l, &avant)) {
            self.noter(avant.message(), Niveau::Ok);
            self.assistant.message = Some(msg!("programmer.lu_dabord", adresse = trois(a)));
            let maj = maj_fiche(&avant);
            self.lu = Some(avant);
            return Ok(maj);
        }
        let ecritures = self.reglages_voulus(&avant, champs)?;
        let attente = self.reprendre(Action::Suivant, champs, &avant)?;
        let mut fiche = avant.clone();
        if !ecritures.is_empty() {
            self.verifier_ecriture(&avant, champs)?;
            if let Some(Ecriture::Adresse { nouvelle, .. }) = ecritures.last() {
                if *nouvelle != a {
                    self.verifier_place_libre(*nouvelle)?;
                }
            }
            let Some(attente) = attente else {
                let total = avant.type_module.and_then(palettes).unwrap_or(80);
                let releve = self.relever(a, total)?;
                let sauvegarde = self.enregistrer(&avant, total, &releve, &ecritures)?;
                let attente = self.attente(Action::Suivant, champs, avant, ecritures, &releve, sauvegarde);
                return self.demander(attente, msg!("programmer.note.reglages"));
            };
            fiche = self.ecrire_reglages(&avant, &attente.ecritures, champs.cavalier)?;
        }
        if champs.cavalier {
            // fenêtre 02 : cavalier à retirer, puis vérification à la vraie adresse
            self.lu = Some(Fiche { adresse: fiche.adresse_lue.unwrap_or(fiche.adresse), ..fiche });
            self.assistant.aller_page(2);
            return Ok(Maj::default());
        }
        self.bouger(Action::Tourner, &Champs { adresse: fiche.adresse.to_string(), ..champs.clone() })?;
        self.assistant.aller_page(3);
        Ok(Maj {
            adresse: Some(fiche.adresse.to_string()),
            module_retire: (a != fiche.adresse).then_some(a),
            ..maj_fiche(&fiche)
        })
    }

    /// Différences entre les cases 3 à 6 et le module, dans l'ordre de
    /// Palinc_Test : type, n° de série, adresse.
    fn reglages_voulus(&self, avant: &Fiche, champs: &Champs) -> Result<Vec<Ecriture>, Echec> {
        let adresse = avant.adresse;
        let simple = type_par_positions(&champs.nb_positions).filter(|t| palettes(*t).is_some());
        let Some(simple) = simple else { return refus(msg!("programmer.nb_positions")) };
        let valeur = if champs.grand { simple | TYPE_LARGE } else { simple };
        let nouvelle = entier(&champs.nouvelle_adresse, msg!("assistant.champ.nouvelle_adresse")).map_err(Echec::Message)?;
        let mut e = Vec::new();
        if avant.type_module != Some(valeur) {
            e.push(Ecriture::Type { adresse, valeur });
        }
        // case vide : le n° reste celui du module (Palinc_Test écrirait la date)
        if !champs.serie.trim().is_empty() && champs.serie.trim() != avant.serie_decimale() {
            let serie = champs.serie.trim().parse::<u32>().ok().filter(|n| i32::try_from(*n).is_ok());
            let Some(serie) = serie else { return refus(msg!("programmer.serie_hors_plage", recu = champs.serie.trim())) };
            e.push(Ecriture::Serie { adresse, valeur: serie.to_be_bytes() });
        }
        if Some(nouvelle) != avant.adresse_lue.map(i64::from) {
            match u8::try_from(nouvelle) {
                Ok(n) if n < 255 => e.push(Ecriture::Adresse { adresse, nouvelle: n }),
                _ => return refus(msg!("assistant.nouvelle_adresse_hors_plage")),
            }
        }
        Ok(e)
    }

    /// Fenêtre 02, cavalier retiré : le module doit répondre à sa vraie adresse
    /// avec les réglages attendus.
    fn suivant_02(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let Some(attendu) = self.lu.clone() else { return refus(msg!("reparer.recherche_dabord")) };
        let fiche = self.lire_ou_dire(attendu.adresse)?;
        self.noter(fiche.message(), Niveau::Ok);
        if !memes_reglages(&fiche, &attendu) {
            return refus(msg!("reparer.adresse_refusee", adresse = trois(attendu.adresse)));
        }
        // le cavalier faussait les adresses : une nouvelle recherche est due
        self.fiches = None;
        let sans = Champs { adresse: fiche.adresse.to_string(), cavalier: false, ..champs.clone() };
        self.bouger(Action::Tourner, &sans)?;
        self.assistant.aller_page(3);
        let maj = Maj { adresse: Some(fiche.adresse.to_string()), cavalier: Some(false), ..maj_fiche(&fiche) };
        self.lu = Some(fiche);
        Ok(maj)
    }

    // ----------------------------------------------------------- calibration
    /// Envoie « la palette visible porte ce numéro ». Un silence n'arrête pas
    /// Palinc_Test : ici il est signalé, et le module doit encore répondre.
    fn envoyer_palette(&mut self, a: u8, numero: u8) -> Result<Fiche, Echec> {
        let e = Ecriture::Palette { adresse: a, numero };
        self.noter(msg!("reparer.envoi", adresse = trois(a), trame = hexa(&e.trame())), Niveau::Alerte);
        self.journal(msg!("programmer.palette_attente"), Niveau::Info);
        match self.modules_cotapi()?.enregistrer_palette(a, numero)? {
            Reponse::Octets(o) => self.noter(msg!("programmer.palette_reponse", octets = hexa(&o)), Niveau::Ok),
            r => {
                if let Some(m) = r.probleme(a) {
                    self.noter(m, Niveau::Alerte);
                }
            }
        }
        match self.modules_cotapi()?.relire(a)? {
            Some(f) => Ok(f),
            None => refus(msg!("assistant.ne_repond_pas", adresse = trois(a))),
        }
    }

    /// Fenêtre 03, premier [Suivant] : la calibration du module change dès ici.
    fn suivant_03(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let a = adresse_visee(champs)?;
        let avant = self.lire_ou_dire(a)?;
        let attente = self.reprendre(Action::Suivant, champs, &avant)?;
        self.verifier_ecriture(&avant, champs)?;
        let Some(total) = avant.type_module.and_then(palettes) else {
            return refus(msg!("programmer.type_sans_palettes", adresse = trois(a), code = decrire_reglage(avant.type_module)));
        };
        let Some(attente) = attente else {
            let releve = self.relever(a, total)?;
            let ecritures = vec![Ecriture::Palette { adresse: a, numero: 0 }];
            let sauvegarde = self.enregistrer(&avant, total, &releve, &ecritures)?;
            let attente = self.attente(Action::Suivant, champs, avant, ecritures, &releve, sauvegarde);
            return self.demander(attente, msg!("programmer.note.calibration"));
        };
        self.calibre = Some((a, attente.sauvegarde));
        self.envoyer_palette(a, 0)?;
        for _ in 0..3 {
            let m = self.modules_cotapi()?;
            m.bouger(PAS, a)?;
            m.attendre(ENTRE_PAS);
        }
        self.noter(msg!("assistant.calibration_demarree", adresse = trois(a)), Niveau::Alerte);
        self.assistant.calib_demarree = true;
        Ok(Maj::default())
    }

    /// Fenêtre 04 : numéro de la palette visible, puis retour en position 0.
    fn suivant_04(&mut self, champs: &Champs) -> Result<Maj, Echec> {
        let a = adresse_visee(champs)?;
        let Some((_, sauvegarde)) = self.calibre.clone().filter(|(calibre, _)| *calibre == a) else {
            return refus(msg!("programmer.autre_module", adresse = trois(a)));
        };
        let avant = self.lire_ou_dire(a)?;
        let attente = self.reprendre(Action::Suivant, champs, &avant)?;
        self.verifier_ecriture(&avant, champs)?;
        let nombre = avant.type_module.and_then(palettes).unwrap_or(0);
        let pos = entier(&champs.position_calib, msg!("assistant.champ.position_calib")).map_err(Echec::Message)?;
        let Some(numero) = u8::try_from(pos).ok().filter(|n| *n < nombre) else {
            let max = nombre.saturating_sub(1).to_string();
            return refus(msg!("assistant.position_calib_hors_plage", position = pos.to_string(), max = max));
        };
        if attente.is_none() {
            let ecritures = vec![Ecriture::Palette { adresse: a, numero }];
            let attente = self.attente(Action::Suivant, champs, avant, ecritures, &Releve::default(), sauvegarde);
            return self.demander(attente, msg!("programmer.note.palette"));
        }
        let fiche = self.envoyer_palette(a, numero)?;
        let lu = fiche.position.map_or("?".into(), |p| p.to_string());
        let niveau = if fiche.position == Some(0) { Niveau::Ok } else { Niveau::Alerte };
        self.noter(msg!("assistant.calibration_enregistree", adresse = trois(a), lu = lu), niveau);
        self.journal(msg!("assistant.retour_zero", adresse = trois(a)), Niveau::Ok);
        self.assistant.calib_validee = true;
        self.assistant.pulses2 = 0;
        Ok(Maj { module: Some(fiche.ligne()), ..Maj::default() })
    }

    /// Table entière : celle de la dernière sauvegarde du module, ou celle que
    /// calcule Palinc_Test d'après la palette visible.
    fn ecrire_calibration(&mut self, action: Action, champs: &Champs) -> Result<Maj, Echec> {
        let a = adresse_visee(champs)?;
        let avant = self.lire_ou_dire(a)?;
        let attente = self.reprendre(action, champs, &avant)?;
        self.verifier_ecriture(&avant, champs)?;
        let Some(total) = avant.type_module.and_then(palettes) else {
            return refus(msg!("programmer.type_sans_palettes", adresse = trois(a), code = decrire_reglage(avant.type_module)));
        };
        let Some(attente) = attente else {
            let releve = self.relever(a, total)?;
            // sans copie entière, l'écriture serait sans retour
            if releve.table.iter().flatten().count() < usize::from(total) {
                return refus(msg!("programmer.table_incomplete", adresse = trois(a)));
            }
            let (table, note) = if action == Action::Restaurer {
                match self.derniere_table(&avant, &releve.table)? {
                    Some((fichier, table)) => (table, msg!("programmer.note.restaurer", fichier = fichier)),
                    None => return refus(msg!("programmer.aucune_sauvegarde", adresse = trois(a))),
                }
            } else {
                let visible = entier(&champs.palette_visible, msg!("programmer.champ.palette")).map_err(Echec::Message)?;
                let table = u8::try_from(visible).ok().zip(releve.impulsions).and_then(|(v, p)| table_calculee(total, p, v));
                let impulsions = releve.impulsions.map_or("?".into(), |p| p.to_string());
                match table {
                    Some(t) => (t, msg!("programmer.note.calculee", numero = visible.to_string(), impulsions = impulsions)),
                    None => {
                        let max = (total - 1).to_string();
                        return refus(msg!("programmer.table_impossible", max = max, impulsions = impulsions));
                    }
                }
            };
            let ecritures = ecritures_table(a, &table);
            let sauvegarde = self.enregistrer(&avant, total, &releve, &ecritures)?;
            let attente = Attente { table, ..self.attente(action, champs, avant, ecritures, &releve, sauvegarde) };
            return self.demander(attente, note);
        };
        // la table calculée part de cette position : le module n'a pas dû bouger
        if action == Action::TableCalculee && self.modules_cotapi()?.lire_reperes(a)?.0 != attente.impulsions {
            return refus(msg!("reparer.change", adresse = trois(a)));
        }
        self.noter(msg!("programmer.table_envoi", adresse = trois(a), nombre = total.to_string()), Niveau::Alerte);
        if let Err((n, lu)) = self.modules_cotapi()?.ecrire_table(a, &attente.table)? {
            return refus(msg!(
                "programmer.table_refusee",
                element = n.to_string(),
                lu = lu.map_or("?".into(), |v| v.to_string()),
                attendu = attente.table[usize::from(n)].to_string(),
            ));
        }
        let fait = msg!("programmer.table_ecrite", adresse = trois(a), nombre = total.to_string());
        self.noter(fait.clone(), Niveau::Ok);
        Ok(Maj { info_module: Some(fait), ..Maj::default() })
    }
}
