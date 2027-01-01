use super::variant_enum;

variant_enum! {
    ButtonVariant {
        #[default] Default => "default",
        Destructive => "destructive",
        Outline => "outline",
        Secondary => "secondary",
        Ghost => "ghost",
        Link => "link",
    }
}

variant_enum! {
    BadgeVariant {
        #[default] Default => "default",
        Secondary => "secondary",
        Destructive => "destructive",
        Outline => "outline",
        Ghost => "ghost",
        Link => "link",
    }
}

variant_enum! {
    ToggleVariant {
        #[default] Default => "default",
        Outline => "outline",
    }
}

variant_enum! {
    AlertVariant {
        #[default] Default => "default",
        Destructive => "destructive",
    }
}

variant_enum! {
    TabsVariant {
        #[default] Default => "default",
        Line => "line",
    }
}

variant_enum! {
    MenuItemVariant {
        #[default] Default => "default",
        Destructive => "destructive",
    }
}

variant_enum! {
    SheetSide {
        #[default] Right => "right",
        Top => "top",
        Bottom => "bottom",
        Left => "left",
    }
}

variant_enum! {
    SidebarVariant {
        #[default] Sidebar => "sidebar",
        Floating => "floating",
        Inset => "inset",
    }
}

variant_enum! {
    SidebarItemVariant {
        #[default] Default => "default",
        Outline => "outline",
    }
}

variant_enum! {
    ItemVariant {
        #[default] Default => "default",
        Outline => "outline",
        Muted => "muted",
    }
}

variant_enum! {
    ToastVariant {
        #[default] Default => "default",
        Success => "success",
        Info => "info",
        Warning => "warning",
        Error => "error",
        Loading => "loading",
    }
}

variant_enum! {
    BubbleVariant {
        #[default] Default => "default",
        Secondary => "secondary",
        Muted => "muted",
        Tinted => "tinted",
        Outline => "outline",
        Ghost => "ghost",
        Destructive => "destructive",
    }
}

variant_enum! {
    MarkerVariant {
        #[default] Default => "default",
        Border => "border",
        Separator => "separator",
    }
}

variant_enum! {
    AttachmentState {
        #[default] Idle => "idle",
        Uploading => "uploading",
        Processing => "processing",
        Error => "error",
        Done => "done",
    }
}

variant_enum! {
    EmptyMediaVariant {
        #[default] Default => "default",
        Icon => "icon",
    }
}

variant_enum! {
    FieldOrientation {
        #[default] Vertical => "vertical",
        Horizontal => "horizontal",
        Responsive => "responsive",
    }
}

variant_enum! {
    AddonAlign {
        #[default] InlineStart => "inline-start",
        InlineEnd => "inline-end",
        BlockStart => "block-start",
        BlockEnd => "block-end",
    }
}

variant_enum! {
    KbdVariant {
        #[default] Default => "default",
        Inverted => "inverted",
    }
}

variant_enum! {
    CalendarDay {
        #[default] Default => "default",
        Today => "today",
        Outside => "outside",
        RangeStart => "range-start",
        RangeMiddle => "range-middle",
        RangeEnd => "range-end",
    }
}
