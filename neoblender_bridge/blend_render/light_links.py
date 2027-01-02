"""Analytic light linking for the disposable project capture."""


class Receivers:
    """One rejection bit per distinct receiver collection, shared by lamps.

    An include list switches the default to excluded. Explicit exclusions
    also work without any inclusions. Direct members override child groups.
    """

    def __init__(self, objects, notes):
        self.groups = {}
        self.unlisted = 0
        self.overrides = {}
        self.notes = notes
        for obj in objects:
            links = obj.light_linking
            if links.blocker_collection:
                notes.add(f"{obj.name_full} / Shadow Linking: using ordinary shadow visibility")
            group = links.receiver_collection
            if not group:
                continue
            if obj.type != "LIGHT":
                notes.add(f"{obj.name_full} / Light Linking: mesh light illuminates all receivers")
                continue
            key = group.name_full
            if key in self.groups:
                continue
            if len(self.groups) == 16:
                notes.add(
                    f"{obj.name_full} / Light Linking: over 16 receiver sets, illuminating all receivers"
                )
                continue
            bit = 1 << len(self.groups)
            self.groups[key] = bit
            states = {}
            for child, entry in zip(group.children, group.collection_children, strict=True):
                include = entry.light_linking.link_state == "INCLUDE"
                for member in child.all_objects:
                    states[member.name_full] = include
            for member, entry in zip(group.objects, group.collection_objects, strict=True):
                states[member.name_full] = entry.light_linking.link_state == "INCLUDE"
            default = not any(states.values())
            if not default:
                self.unlisted |= bit
            for name, value in states.items():
                if value != default:
                    self.overrides[name] = self.overrides.get(name, 0) | bit

    def mask(self, obj):
        return self.unlisted ^ self.overrides.get(obj.name_full, 0)

    def lamp(self, obj):
        group = obj.light_linking.receiver_collection
        if group:
            flag = self.groups.get(group.name_full)
            if flag is None:
                self.notes.add(
                    f"{obj.name_full} / Light Linking: unknown receiver set, illuminating all receivers"
                )
            return flag or 0
        return 0
