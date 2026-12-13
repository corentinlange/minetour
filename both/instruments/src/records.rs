//! The teuf records a band beats as it plays, told once per tune played:
//! when it ends, or when its teuf falls back. The tune's record is told to
//! everyone, else each player's own record to them alone.

/// A teuf below this is no record worth telling.
const RECORD_FROM: u32 = 20;
/// Told once the teuf falls this far below its best.
const FALL: u32 = 10;

/// What a band beat while playing a tune.
#[derive(Clone, Debug, PartialEq)]
pub struct Feat {
    pub session: u32,
    pub tune: String,
    /// The band's best teuf on it.
    pub teuf: u32,
    /// The players who beat their own best: their UUID and new best.
    pub personal: Vec<(u128, u32)>,
    /// The players, when the tune's record fell.
    pub band: Option<Vec<String>>,
}

#[derive(Default)]
pub struct Records {
    pending: Vec<Feat>,
    /// The sessions already told about.
    told: Vec<u32>,
}

impl Records {
    /// Session `session` plays `tune` at `teuf`: `personal` beat their own
    /// best, and `band` (its players) the tune's record if it fell.
    pub fn saw(
        &mut self,
        session: u32,
        tune: &str,
        teuf: u32,
        personal: &[u128],
        band: Option<Vec<String>>,
    ) {
        if teuf < RECORD_FROM || self.told.contains(&session) {
            return;
        }
        if personal.is_empty() && band.is_none() {
            return;
        }
        if !self.pending.iter().any(|f| f.session == session) {
            self.pending.push(Feat {
                session,
                tune: tune.to_owned(),
                teuf,
                personal: Vec::new(),
                band: None,
            });
        }
        let Some(feat) = self.pending.iter_mut().find(|f| f.session == session) else {
            return;
        };
        feat.teuf = feat.teuf.max(teuf);
        for uuid in personal {
            match feat.personal.iter_mut().find(|(u, _)| u == uuid) {
                Some((_, best)) => *best = (*best).max(teuf),
                None => feat.personal.push((*uuid, teuf)),
            }
        }
        if band.is_some() {
            feat.band = band;
        }
    }

    /// The feats to tell now, given the sessions `playing` (id, teuf): those
    /// of the sessions that ended, and those whose teuf fell back.
    pub fn due(&mut self, playing: &[(u32, u32)]) -> Vec<Feat> {
        let now = |session| playing.iter().find(|(id, _)| *id == session).map(|p| p.1);
        let (due, pending) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|f: &Feat| now(f.session).is_none_or(|teuf| teuf + FALL <= f.teuf));
        self.pending = pending;
        self.told.retain(|id| now(*id).is_some());
        self.told.extend(due.iter().map(|f: &Feat| f.session));
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn told_once_when_the_teuf_falls_or_the_tune_ends() {
        let mut r = Records::default();
        r.saw(1, "Les Saints", 15, &[7], None);
        assert!(r.due(&[(1, 15)]).is_empty(), "too small to tell");
        r.saw(1, "Les Saints", 30, &[7], None);
        r.saw(1, "Les Saints", 45, &[7, 8], Some(vec!["Kero".into()]));
        assert!(r.due(&[(1, 40)]).is_empty(), "still going");
        let told = r.due(&[(1, 35)]);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].teuf, 45);
        assert_eq!(told[0].personal, vec![(7, 45), (8, 45)]);
        assert_eq!(told[0].band, Some(vec!["Kero".to_owned()]));
        // Once per tune played: what comes after is kept quiet.
        r.saw(1, "Les Saints", 60, &[7], None);
        assert!(r.due(&[(1, 60)]).is_empty());
        assert!(r.due(&[]).is_empty());
        // Another tune, told as it ends.
        r.saw(2, "Marche", 25, &[7], None);
        let told = r.due(&[]);
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].band, None);
    }
}
