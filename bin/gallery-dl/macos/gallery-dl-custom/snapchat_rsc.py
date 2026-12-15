# -*- coding: utf-8 -*-

# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.

"""Extractors for https://www.snapchat.com/ (unofficial local override)

AI-written workaround for codeberg mikf/gallery-dl#641; not an upstream
contribution. Load it through extractor.module-sources under a file name
other than snapchat.py, e.g.
    "extractor": {"module-sources": ["/path/to/this/dir", null]}
It reads both page formats snapchat.com has served: App Router (RSC flight
data in self.__next_f.push() chunks) and the older Pages Router
(__NEXT_DATA__, handled with the built-in extractor's helpers).
archive_fmt is "{id}_{file_id}", not the built-in one: existing archive
entries will not match and those files will be downloaded again.
"""

from gallery_dl.extractor.common import Extractor, Message
from gallery_dl.extractor import snapchat as _stock
from gallery_dl import text, util
from gallery_dl.version import __version__ as _GDL_VERSION

PLUGIN_VERSION = 1
DIAG_PREFIX = "[jj-snapchat] "
_announced = False

_NEXT_DATA = 'id="__NEXT_DATA__"'

BASE_PATTERN = r"(?:https?://)?(?:www\.)?snapchat\.com"
USER = r"(?:@|add/)([^/\?#]+)"
USER_PATTERN = f"{BASE_PATTERN}/{USER}"


class SnapchatExtractor(Extractor):
    """Base class for Snapchat extractors"""
    category = "snapchat"
    directory_fmt = ("{category}", "{user}")
    filename_fmt = (
        "{date:?/ /}{id}{num:?_//>02} {title[b:150]}{file_id:? [/]/}"
        ".{extension}")
    # Snapchat no longer exposes per-snap timestamps ({date} is the post
    # time of the whole story or highlight) and reorders the snaps of a
    # highlight over time ({num} changes), but a snap's media ID is stable
    archive_fmt = "{id}_{file_id}"
    root = "https://www.snapchat.com"
    cookies_domain = ".snapchat.com"

    def initialize(self):
        global _announced
        if not _announced:
            _announced = True
            self.log.info("%s%s", DIAG_PREFIX, util.json_dumps(
                {"plugin": PLUGIN_VERSION, "gallery_dl": _GDL_VERSION}))
        Extractor.initialize(self)

    # snapchat.com has served both the App Router (RSC flight data) and the
    # older Pages Router (__NEXT_DATA__) page formats, switching between them
    # (App Router 2026-11-17, back to __NEXT_DATA__ 2026-11-18). Pages in the
    # old format are read with the stock extractor's helpers; items keep this
    # module's archive_fmt, whose keys match for both formats.
    _request_next_data = _stock.SnapchatExtractor._request_next_data
    _next_avatar = _stock.SnapchatExtractor._extract_avatar
    _extract_story = _stock.SnapchatExtractor._extract_story
    _extract_spotlight_feed = _stock.SnapchatExtractor._extract_spotlight_feed
    _extract_post = _stock.SnapchatExtractor._extract_post
    _extract_story_item = _stock.SnapchatExtractor._extract_story_item
    _extract_spotlight_item = _stock.SnapchatExtractor._extract_spotlight_item

    def _request_page(self, url):
        """Return ("next", pageProps) or ("rsc", flight rows) for a page"""
        page = self.request(url).text
        if _NEXT_DATA in page:
            return "next", self._extract_nextdata(page)["props"]["pageProps"]
        return "rsc", self._parse_flight(page, url)

    def _is_next_page(self):
        """Fetch self.url once to see which format the site serves"""
        return _NEXT_DATA in self.request(self.url).text

    def _next_profile(self, nd, user):
        """(profile, stories, spotlights) of a __NEXT_DATA__ profile page

        stories/spotlights are zero-argument callables returning (url, data),
        each item tagged like the RSC path:
        'highlight' True/False on story snaps, absent on spotlights.
        """
        up = nd.get("userProfile") or {}
        profile = up.get("publicProfileInfo")
        if not isinstance(profile, dict):
            raise self.exc.NotFoundError("user profile")
        nd["user"] = user

        def story_snaps(story, highlight):
            for snap in story.get("snapList") or ():
                def pair(story=story, snap=snap, highlight=highlight):
                    url, data = self._extract_story_item(story.copy(), snap)
                    data["highlight"] = highlight
                    data["user"] = user
                    return url, data
                yield pair

        stories = []
        if isinstance(nd.get("story"), dict):            # current story
            stories.extend(story_snaps(nd["story"], False))
        for story in nd.get("curatedHighlights") or ():
            stories.extend(story_snaps(story, True))

        spotlights = []
        for spot in nd.get("spotlightHighlights") or ():
            for snap in spot.get("snapList") or ():
                def pair(spot=spot, snap=snap):
                    url, data = self._extract_spotlight_item(spot.copy(), snap)
                    data["user"] = user
                    return url, data
                spotlights.append(pair)
        return profile, stories, spotlights

    def _next_user_items(self, nd, user, avatar, stories, spotlights):
        profile, story_pairs, spot_pairs = self._next_profile(nd, user)
        yield Message.Directory, "", {"user": user, **profile}
        if avatar:
            yield from self._yield_all(
                (lambda: self._next_avatar(nd),), "avatar")
        if stories:
            yield from self._yield_all(story_pairs, "story snap")
        if spotlights:
            yield from self._yield_all(spot_pairs, "spotlight")

    def _request_flight(self, url):
        """Return the decoded React Server Components rows of a page"""
        return self._parse_flight(self.request(url).text, url)

    def _parse_flight(self, page, url):
        """Decode the App Router's self.__next_f.push() RSC chunks"""
        chunks = []
        for push in text.extract_iter(
                page, "self.__next_f.push(", ")</script>"):
            try:
                kind, *data = util.json_loads(push)
            except ValueError:
                continue
            if kind == 1 and data:
                chunks.append(data[0])

        # rows are "<hex id>:<payload>"; JSON payloads end with a newline,
        # length-prefixed ones ("T1a2,<text>", "o0,", ...) count UTF-8 bytes
        data = "".join(chunks).encode()
        rows = []
        pos = 0
        while True:
            colon = data.find(b":", pos)
            if colon < 0:
                break
            match = util.re_compile(rb"[A-Za-z]([0-9a-fA-F]+),").match(
                data, colon + 1)
            if match:
                pos = match.end() + int(match[1], 16)
                continue
            end = data.find(b"\n", colon)
            if end < 0:
                end = len(data)
            value = data[colon+1:end]
            if value[:1] in (b"[", b"{"):
                try:
                    rows.append(self._undefined_to_none(
                        util.json_loads(value.decode())))
                except ValueError:
                    pass
            pos = end + 1
        if not rows:
            self.log.debug("%s: no page data found", url)
        return rows

    def _undefined_to_none(self, obj):
        """React encodes 'undefined' as the string "$undefined" """
        if isinstance(obj, dict):
            return {k: self._undefined_to_none(v) for k, v in obj.items()}
        if isinstance(obj, list):
            return [self._undefined_to_none(v) for v in obj]
        return None if obj == "$undefined" else obj

    def _find(self, rows, key):
        """Yield every dict in 'rows' that contains 'key'"""
        stack = [rows]
        while stack:
            obj = stack.pop()
            if isinstance(obj, dict):
                if key in obj:
                    yield obj
                stack.extend(reversed(list(obj.values())))
            elif isinstance(obj, list):
                stack.extend(reversed(obj))

    def _profile(self, rows):
        for obj in self._find(rows, "publicProfile"):
            if isinstance(obj["publicProfile"], dict):
                return obj["publicProfile"]
        raise self.exc.NotFoundError("user profile")

    def _ts(self, ms):
        return self.parse_timestamp(str(ms)[:-3]) if ms else None

    def _rsc_avatar(self, profile, user):
        metadata = profile.copy()
        url = metadata["profilePictureUrl"]
        text.nameext_from_url(url, metadata)
        timestamp = (metadata.get("lastUpdateTimestampMs") or
                     metadata.get("creationTimestampMs"))

        metadata.update({
            "type"     : "avatar",
            # Unfortunately, the file extension is non-standard.
            # We'll need to overwrite it.
            "extension": "jpg",
            "date"     : self._ts(timestamp),
            "id"       : metadata["username"],
            "file_id"  : url.rpartition("/")[2].rpartition(".")[0],
            "num"      : 0,
            "url"      : url,
            "user"     : user,
        })
        return url, metadata

    def _profile_posts(self, rows):
        """Return (stories, spotlights) listed on a profile page

        stories:    [(story_id, title, posted_ms, highlight, sequence)]
        spotlights: [(tile, video)]
        """
        stories = {}
        spotlights = {}
        active = None

        for profile in self._find(rows, "activeStory"):
            if isinstance(profile["activeStory"], dict):
                active = profile["activeStory"].get("postedAtMs")
                break

        for obj in self._find(rows, "playback"):
            playback = obj["playback"]
            if not isinstance(playback, dict):
                continue    # a reference to an object listed elsewhere
            tile = obj.get("tile") or {}
            kind = playback.get("kind")

            if kind == "story":
                story_id = tile.get("id") or obj.get("id")
                href = tile.get("href") or obj.get("href") or ""
                highlight = "/highlight/" in href
                stories[story_id] = (
                    story_id,
                    tile.get("title") if highlight else None,
                    obj.get("postedAtMs") or (None if highlight else active),
                    highlight,
                    playback["sequence"]["items"],
                )
            elif kind == "spotlight":
                video = playback["video"]
                spotlights[video["id"]] = (tile, video)

        return list(stories.values()), list(spotlights.values())

    def _story_items(self, story, user):
        story_id, title, posted_ms, highlight, items = story
        date = self._ts(posted_ms)
        for num, item in enumerate(items, 1):
            url = item["src"]
            video = item.get("kind") == "video"
            data = text.nameext_from_url(url, {})
            data.update({
                "type"     : "video" if video else "image",
                "extension": "mp4" if video else "jpg",
                "date"     : date,
                # snaps of a highlight share the highlight's ID,
                # those of a "timed" story have their own
                "id"       : story_id if highlight else item["id"],
                "story_id" : story_id,
                "highlight": highlight,
                "num"      : num,
                "title"    : title or "Snapchat Story",
                "file_id"  : url.partition("?")[0].rpartition("/")[2],
                "url"      : url,
                "user"     : user,
            })
            yield url, data

    def _spotlight_item(self, tile, video, user):
        url = video["videoUrl"]
        data = text.nameext_from_url(url, {})
        data.update(video)
        data.update({
            "type"     : "video",
            "extension": "mp4",
            "date"     : self._ts(video.get("uploadTimestampMs")),
            "id"       : video["id"],
            "num"      : 1,
            "title"    : (tile.get("title") or video.get("caption") or
                          "Snapchat Spotlight"),
            "description": tile.get("description"),
            "file_id"  : url.partition("?")[0].rpartition("/")[2],
            "url"      : url,
            "user"     : video.get("postingUsername") or user,
        })
        return url, data

    def _yield_all(self, pairs, what):
        for num, pair in enumerate(pairs, 1):
            try:
                url, data = pair()
                yield Message.Url, url, data
            except Exception as exc:
                self.log.traceback(exc)
                self.log.error("%s: Failed to extract %s %d (%s: %s)",
                               self.url, what, num,
                               exc.__class__.__name__, exc)

    def _yield_stories(self, stories, user):
        for num, story in enumerate(stories, 1):
            try:
                for url, data in self._story_items(story, user):
                    yield Message.Url, url, data
            except Exception as exc:
                self.log.traceback(exc)
                self.log.error("%s: Failed to extract story %d (%s: %s)",
                               self.url, num, exc.__class__.__name__, exc)

    def _yield_spotlights(self, spotlights, user):
        return self._yield_all(
            [(lambda t=t, v=v: self._spotlight_item(t, v, user))
             for t, v in spotlights], "spotlight")


class SnapchatAvatarExtractor(SnapchatExtractor):
    """Extracts a Snapchat user's avatar"""
    subcategory = "avatar"
    pattern = USER_PATTERN + r"/avatar"
    example = "https://www.snapchat.com/@username/avatar"

    def items(self):
        user = self.groups[0]
        kind, rows = self._request_page(f"{self.root}/@{user}")
        if kind == "next":
            self._next_profile(rows, user)              # NotFoundError check
            url, data = self._next_avatar(rows)
        else:
            url, data = self._rsc_avatar(self._profile(rows), user)
        yield Message.Directory, "", data
        yield Message.Url, url, data


class SnapchatStoryExtractor(SnapchatExtractor):
    """Extracts an individual or timed story"""
    subcategory = "story"
    # The {20,} stops /stories and /spotlights URLs from matching with this
    # one. It is used to match against "timed" stories such as this one:
    # https://www.snapchat.com/@snackattackshow/
    # PnJFM8uuTRWo90OsrEH5pwAAgeGZvd2RrZGxxAZ1I2NonAZ1I2NmfAAAAAA.
    pattern = USER_PATTERN + r"/(highlight/)?([^/\?#]{20,})"
    example = ("https://www.snapchat.com/@username/highlight"
               "/c3050cba-2f43-4e06-8ac4-d79069bac22f")

    def items(self):
        user, highlight, story_id = self.groups
        if self._is_next_page():
            yield from _stock.SnapchatStoryExtractor.items(self)
            return
        rows = self._request_flight(self.url)

        if highlight:
            # a highlight page holds one sequence next to its storyId
            title = None
            for obj in self._find(rows, "title"):
                if obj.get("username") and isinstance(obj["title"], str):
                    title = obj["title"]
                    break
            for obj in self._find(rows, "sequence"):
                if obj.get("storyId", story_id) == story_id:
                    story = (story_id, title, None, True,
                             obj["sequence"]["items"])
                    break
            else:
                raise self.exc.NotFoundError("highlight")
        else:
            # a timed story is rendered as part of the profile page
            stories, _ = self._profile_posts(rows)
            for story in stories:
                if story[0] == story_id:
                    break
            else:
                raise self.exc.NotFoundError("story")

        yield Message.Directory, "", {"user": user, "id": story_id}
        yield from self._yield_stories((story,), user)


class SnapchatSpotlightExtractor(SnapchatExtractor):
    """Extracts an individual spotlight post"""
    subcategory = "spotlight"
    pattern = rf"{BASE_PATTERN}/(?:{USER}/)?spotlight/([^/\?#]+)"
    example = ("https://www.snapchat.com/spotlight"
               "/W7_EDlXWTBiXAEEniNoMPwAAYdGFzb3FpYXVuAZqDMm6sAZqDMm6VAAAAAQ")

    def items(self):
        user, video_id = self.groups
        if self._is_next_page():
            yield from _stock.SnapchatSpotlightExtractor.items(self)
            return
        rows = self._request_flight(self.url)
        for obj in self._find(rows, "videoId"):
            if obj["videoId"] == video_id and \
                    isinstance(obj.get("video"), dict):
                video = obj["video"]
                break
        else:
            raise self.exc.NotFoundError("spotlight")

        url, data = self._spotlight_item({}, video, user)
        yield Message.Directory, "", data
        yield Message.Url, url, data


class SnapchatLimitedSupportExtractor(SnapchatExtractor):
    """Notifies the user that this subcategory is only partially supported"""
    _user_has_been_alerted = False

    def _init(self):
        if not SnapchatLimitedSupportExtractor._user_has_been_alerted:
            subcategory = self.subcategory
            if subcategory == "user":
                subcategory += "s"
            self.log.warning("Be aware that support for Snapchat %s is "
                             "limited, you may not be able to download every "
                             "post!", subcategory)
            SnapchatLimitedSupportExtractor._user_has_been_alerted = True


class SnapchatStoriesExtractor(SnapchatLimitedSupportExtractor):
    """Extracts every [known] story belonging to a single Snapchat user"""
    subcategory = "stories"
    pattern = USER_PATTERN + r"/(?:stories|highlights)"
    example = "https://www.snapchat.com/@username/stories"

    def items(self):
        user = self.groups[0]
        kind, rows = self._request_page(f"{self.root}/@{user}")
        if kind == "next":
            yield from self._next_user_items(rows, user, False, True, False)
            return
        profile = self._profile(rows)
        stories, _ = self._profile_posts(rows)

        yield Message.Directory, "", {"user": user, **profile}
        yield from self._yield_stories(stories, user)


class SnapchatSpotlightsExtractor(SnapchatLimitedSupportExtractor):
    """Extracts every [known] spotlight belonging to a single Snapchat user"""
    subcategory = "spotlights"
    pattern = USER_PATTERN + r"/spotlights"
    example = "https://www.snapchat.com/@username/spotlights"

    def items(self):
        user = self.groups[0]
        kind, rows = self._request_page(f"{self.root}/@{user}")
        if kind == "next":
            yield from self._next_user_items(rows, user, False, False, True)
            return
        profile = self._profile(rows)
        _, spotlights = self._profile_posts(rows)

        yield Message.Directory, "", {"user": user, **profile}
        yield from self._yield_spotlights(spotlights, user)


class SnapchatUserExtractor(SnapchatLimitedSupportExtractor):
    """Extractor for a Snapchat user profile"""
    subcategory = "user"
    pattern = USER_PATTERN + r"$"
    example = "https://www.snapchat.com/@username"

    def items(self):
        user = self.groups[0]
        kind, rows = self._request_page(f"{self.root}/@{user}")
        if kind == "next":
            yield from self._next_user_items(rows, user, True, True, True)
            return
        profile = self._profile(rows)
        stories, spotlights = self._profile_posts(rows)

        yield Message.Directory, "", {"user": user, **profile}
        yield from self._yield_all(
            (lambda: self._rsc_avatar(profile, user),), "avatar")
        yield from self._yield_stories(stories, user)
        yield from self._yield_spotlights(spotlights, user)
