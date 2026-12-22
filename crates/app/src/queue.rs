//! Antrean putar: isi playlist yang sedang diputar, atau video yang dipilih
//! pengguna untuk diputar berikutnya.

use bftx_video_core::model::Video;

/// `videos[index]` adalah video yang sedang ditonton.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Queue {
    /// Nama playlist-nya. Kosong untuk antrean yang disusun sendiri.
    pub title: Option<String>,
    pub videos: Vec<Video>,
    pub index: usize,
}

impl Queue {
    pub fn playlist(title: String, videos: Vec<Video>, index: usize) -> Queue {
        let index = index.min(videos.len().saturating_sub(1));
        Queue { title: Some(title), videos, index }
    }

    pub fn next(&self) -> Option<&Video> {
        self.videos.get(self.index + 1)
    }

    pub fn previous(&self) -> Option<&Video> {
        self.videos.get(self.index.checked_sub(1)?)
    }

    /// Pindah ke video ke-`index`.
    pub fn go(&mut self, index: usize) -> Option<&Video> {
        let video = self.videos.get(index)?;
        self.index = index;
        Some(video)
    }

    /// Pengguna membuka `video` sendiri. Playlist yang tidak memuatnya
    /// ditinggalkan, sedangkan video yang sudah dipilih untuk diputar
    /// berikutnya tetap menunggu.
    pub fn open(&mut self, video: &Video) {
        if let Some(index) = self.videos.iter().position(|queued| queued.id == video.id) {
            self.index = index;
            return;
        }
        if self.title.is_some() || self.videos.is_empty() {
            *self = Queue { title: None, videos: vec![video.clone()], index: 0 };
        } else {
            self.videos.drain(..=self.index);
            self.videos.insert(0, video.clone());
            self.index = 0;
        }
    }

    /// Memasang `video` tepat sesudah yang sedang ditonton.
    pub fn add_next(&mut self, video: Video) {
        if self.videos.get(self.index).is_some_and(|current| current.id == video.id) {
            return;
        }
        if let Some(place) = self.videos.iter().position(|queued| queued.id == video.id) {
            self.videos.remove(place);
            self.index -= usize::from(place < self.index);
        }
        let place = (self.index + 1).min(self.videos.len());
        self.videos.insert(place, video);
    }

    /// Mengeluarkan video ke-`index`. Video yang sedang ditonton tidak bisa
    /// dikeluarkan.
    pub fn remove(&mut self, index: usize) {
        if index != self.index && index < self.videos.len() {
            self.videos.remove(index);
            self.index -= usize::from(index < self.index);
        }
    }

    pub fn clear(&mut self) {
        *self = Queue::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(id: &str) -> Video {
        Video { id: id.to_owned(), ..Video::default() }
    }

    fn state(queue: &Queue) -> (String, usize) {
        (queue.videos.iter().map(|video| video.id.as_str()).collect::<Vec<_>>().join(" "), queue.index)
    }

    #[test]
    fn videos_picked_for_later_survive_opening_another_one() {
        let mut queue = Queue::default();
        queue.open(&video("a"));
        queue.add_next(video("b"));
        queue.add_next(video("c"));
        assert_eq!(state(&queue), ("a c b".to_owned(), 0));
        queue.open(&video("x"));
        assert_eq!(state(&queue), ("x c b".to_owned(), 0));
        queue.open(&video("c"));
        assert_eq!(state(&queue), ("x c b".to_owned(), 1), "yang ada di antrean cukup dilompati ke sana");
        queue.add_next(video("x"));
        assert_eq!(state(&queue), ("c x b".to_owned(), 0), "dipindahkan, tidak dobel");
        queue.add_next(video("c"));
        assert_eq!(state(&queue), ("c x b".to_owned(), 0), "yang sedang ditonton tetap di tempatnya");
    }

    #[test]
    fn a_playlist_is_left_when_another_video_is_opened() {
        let mut queue = Queue::playlist("Daftar".to_owned(), vec![video("a"), video("b"), video("c")], 1);
        assert_eq!(queue.next().unwrap().id, "c");
        assert_eq!(queue.previous().unwrap().id, "a");
        queue.open(&video("c"));
        assert_eq!((queue.index, queue.next()), (2, None));
        queue.open(&video("x"));
        assert_eq!((state(&queue), queue.title.clone()), (("x".to_owned(), 0), None));
    }

    #[test]
    fn removing_keeps_the_current_video() {
        let mut queue = Queue::playlist("Daftar".to_owned(), vec![video("a"), video("b"), video("c")], 1);
        queue.remove(1);
        assert_eq!(state(&queue), ("a b c".to_owned(), 1));
        queue.remove(0);
        assert_eq!(state(&queue), ("b c".to_owned(), 0));
        queue.remove(9);
        assert_eq!(state(&queue), ("b c".to_owned(), 0));
        assert_eq!(queue.go(1).unwrap().id, "c");
        assert!(queue.go(5).is_none());
        assert_eq!(queue.index, 1);
    }
}
