//! The layout of the window, written in the XML of Raven.
//!
//! A text written `@key` is a translation: Raven replaces it when the
//! language changes. The headers of the table are set from the code, because
//! the columns of a table are read by the table itself and not by the
//! translation system.
//!
//! The window is made of five parts: the bar at the top (the title, the
//! search and the buttons of the program), the side bar (where the packages
//! are chosen: by the program that installed them, or by what they are), the
//! list of the packages, the details of the package that is selected, and the
//! bar at the bottom, where the program says what it is doing.
//!
//! The side bar is one card with sections, not a stack of cards: the eye
//! reads one surface, and the separators say where one group of filters ends
//! and the next begins. The details are one card too, and they are put away
//! while nothing is selected: the list then takes the room, instead of a
//! panel that holds a single line of advice.

/// The window: toolbar, filters, list, details, status bar and the panel that
/// asks before removing anything.
pub const WINDOW_XML: &str = r##"
<Window Title="@app.title" Width="1280" Height="760" MinWidth="1040" MinHeight="640"
        CustomHeader="true" Backdrop="Transparent">
    <Shortcut Keys="Ctrl+F" Action="focus:search"/>
    <Shortcut Keys="Ctrl+R" Action="app.reload"/>
    <Shortcut Keys="F5" Action="app.reload"/>
    <Shortcut Keys="Ctrl+A" Action="app.select.all"/>
    <Shortcut Keys="Delete" Action="app.remove"/>
    <Shortcut Keys="Ctrl+Q" Action="app.quit"/>
    <Shortcut Keys="Escape" Action="app.escape"/>

    <Overlay Name="root">
        <VBox Name="main" Spacing="0">

            <!-- the bar at the top: the title of the window, the search and
                 the buttons of the program. It takes the color of the
                 window: no surface of its own -->
            <HeaderBar Name="header" Buttons="All" Background="false" Title="" TitleAlign="Left" Height="56">
                <HBox Spacing="10" Slot.Fill="1" Slot.Padding="10,0,12,0">
                    <HBox Spacing="9" Slot.VAlign="Center">
                        <Image Name="brand" Width="28" CornerRadius="7" Slot.VAlign="Center"/>
                        <Label Name="app_name" Class="title" Text="@app.title" TextSize="17" Slot.VAlign="Center"/>
                    </HBox>
                    <TextInput Name="search" Placeholder="@toolbar.search.ph" Width="300" MaxWidth="420"
                               Slot.Fill="1" Slot.VAlign="Center"/>
                    <Spacer Slot.Fill="1"/>
                    <!-- the work of the program: read the packages again, or
                         take the ones nothing needs. Kept apart from the
                         buttons of the look -->
                    <HBox Spacing="2" Slot.VAlign="Center">
                        <Button Name="reload" Text="@toolbar.reload" Style="Flat" Class="quiet"
                                OnClicked="app.reload" Tooltip="@toolbar.reload.tip" Slot.HAlign="Right"/>
                        <Button Name="history" Text="@action.history" Style="Flat" Class="quiet"
                                OnClicked="app.history.open" Tooltip="@history.title" Slot.HAlign="Right"/>
                    </HBox>
                    <Separator Orientation="Vertical" Height="20" Slot.VAlign="Center"/>
                    <!-- the look of the window: a circle of two halves opens
                         the list of the themes of Raven -->
                    <HBox Spacing="2" Slot.VAlign="Center">
                        <Button Name="theme" Text="◐" Style="Flat" Class="quiet"
                                OnClicked="app.theme" Tooltip="@toolbar.theme.tip" Slot.HAlign="Right"/>
                        <Button Name="settings" Text="⚙" Style="Flat" Class="quiet"
                                OnClicked="app.settings" Tooltip="@toolbar.settings.tip" Slot.HAlign="Right"/>
                    </HBox>
                </HBox>
            </HeaderBar>
            <Separator/>

            <!-- the middle: the side bar, the list, the details -->
            <Splitter Name="split" Orientation="Horizontal" Slot.Fill="1" MinPaneSize="150">

                <!-- the side bar: one card, three sections -->
                <VBox Name="sidebar" Spacing="10" Slot.Fill="1" Slot.Padding="12,10,10,10">
                    <!-- The card scrolls as one piece in a short window: every
                         filter and both maintenance buttons stay reachable.
                         Solid keeps the thumb in view without a hover. -->
                    <ScrollBox Name="sidebar_scroll" Material="Solid" Slot.Fill="1">
                        <Border Class="card" Padding="12">
                            <VBox Spacing="6">
                                <Label Class="eyebrow" Text="@filter.sources" Slot.Padding="2,0,2,4"/>
                                <!-- Six lines: on a distribution that offers
                                     all of apt, flatpak, snap, appimage and
                                     programs by hand, every source is seen
                                     without scrolling the list. -->
                                <ListView Name="sources" Height="216"/>
                                <Separator/>
                                <Label Class="eyebrow" Text="@filter.kind" Slot.Padding="2,0,2,4"/>
                                <Checkbox Name="kind_any" Text="@kind.filter.any" Style="Radio" Checked="true" OnChanged="app.kind"/>
                                <Checkbox Name="kind_application" Text="@kind.filter.application" Style="Radio" OnChanged="app.kind"/>
                                <Checkbox Name="kind_driver" Text="@kind.filter.driver" Style="Radio" OnChanged="app.kind"/>
                                <Checkbox Name="kind_library" Text="@kind.filter.library" Style="Radio" OnChanged="app.kind"/>
                                <Checkbox Name="kind_dependency" Text="@kind.filter.dependency" Style="Radio" OnChanged="app.kind"/>
                                <Checkbox Name="kind_essential" Text="@kind.filter.essential" Style="Radio" OnChanged="app.kind"/>
                                <Separator/>
                                <Label Class="eyebrow" Text="@filter.maintenance" Slot.Padding="2,0,2,0"/>
                                <!-- the two pictures are set on the images after
                                     the window is built: they are embedded in the
                                     binary, like the mark in the header -->
                                <HBox Spacing="8" Slot.HAlign="Fill">
                                    <Image Name="oldkernel_icon" Width="24" Height="24" Stretch="Fit"/>
                                    <Button Name="old_kernels" Text="@action.old_kernels" Style="Flat" Class="quiet"
                                            OnClicked="app.kernels.open" Tooltip="@action.old_kernels.tip"
                                            Slot.Fill="1" Slot.VAlign="Center"/>
                                </HBox>
                                <HBox Spacing="8" Slot.HAlign="Fill">
                                    <Image Name="cleanorphan_icon" Width="24" Height="24" Stretch="Fit"/>
                                    <Button Name="clean_orphans" Text="@action.clean_orphans" Style="Flat" Class="quiet"
                                            OnClicked="app.orphans.open" Tooltip="@action.clean_orphans.tip"
                                            Slot.Fill="1" Slot.VAlign="Center"/>
                                </HBox>
                            </VBox>
                        </Border>
                    </ScrollBox>
                </VBox>

                <!-- the list: one card that fills the column. The actions are
                     in the bar under the splitter, so the bottom of this card
                     ends at the same line as the other panels. -->
                <VBox Spacing="8" Slot.Fill="3.5" Slot.Padding="0,10,10,10">
                    <Border Class="card" Slot.Fill="1">
                        <Overlay Name="table_layer">
                            <!-- Solid keeps the scroll thumb in view. The glass
                                 scrollbar only appears while the pointer moves
                                 over the list, and thousands of rows need a
                                 handle that can be dragged at any time. -->
                            <Table Name="table" Material="Solid" ShowHeader="true" Striped="true"
                                   GridLines="false" Slot.Fill="1">
                                <Column Header="" Width="38" Fill="0" Sortable="false"/>
                                <Column Header="Name" Width="200" Fill="4" Sortable="true"/>
                                <Column Header="Version" Width="156" Fill="1" Sortable="true"/>
                                <Column Header="Source" Width="116" Fill="0" Sortable="true"/>
                                <Column Header="Kind" Width="116" Fill="1" Sortable="true"/>
                                <Column Header="Size" Width="84" Fill="0" Sortable="true"/>
                            </Table>
                            <!-- what the list says while it is empty: the
                                 packages are being read, or nothing matches -->
                            <Label Name="table_note" Class="empty" Text="" Wrap="true" Width="420"
                                   Slot.HAlign="Center" Slot.VAlign="Center"/>
                        </Overlay>
                    </Border>
                </VBox>

                <!-- the details: one card, and it is put away while nothing
                     is selected -->
                <ScrollBox Name="details_box" Slot.Fill="1.5">
                    <VBox Name="details" Spacing="10" Slot.Padding="10">
                        <Border Class="card" Padding="16">
                            <VBox Name="d_body" Spacing="12">

                                <!-- the name, its mark and its pills -->
                                <HBox Spacing="12">
                                    <Border Name="d_badge" Class="badge" Width="56" Height="56">
                                        <Overlay Name="d_badge_box">
                                            <Label Name="d_initial" Class="badge-text" TextSize="22" Text=""
                                                   Slot.HAlign="Center" Slot.VAlign="Center"/>
                                            <Image Name="d_icon" Visibility="Collapsed"
                                                   Slot.HAlign="Center" Slot.VAlign="Center"/>
                                        </Overlay>
                                    </Border>
                                    <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                                        <Label Name="d_name" Class="title" TextSize="20" Text="" Wrap="true"/>
                                        <Label Name="d_flag" Class="hint" Text="" Wrap="true"/>
                                    </VBox>
                                </HBox>
                                <HBox Spacing="6">
                                    <Border Class="chip" Padding="8,3,8,3">
                                        <Label Name="d_kind" Class="chip-text" Text=""/>
                                    </Border>
                                    <Border Class="chip" Padding="8,3,8,3">
                                        <Label Name="d_backend" Class="chip-text" Text=""/>
                                    </Border>
                                    <Border Class="chip" Padding="8,3,8,3">
                                        <Label Name="d_scope" Class="chip-text" Text=""/>
                                    </Border>
                                </HBox>

                                <Separator/>

                                <!-- the facts, one row each: a label of its
                                     own, and the value that answers it -->
                                <HBox Spacing="12">
                                    <Label Class="eyebrow" Text="@details.version" Width="84"/>
                                    <Label Name="d_version" Class="row" Wrap="true" Slot.Fill="1"/>
                                </HBox>
                                <HBox Spacing="12">
                                    <Label Class="eyebrow" Text="@details.size" Width="84"/>
                                    <Label Name="d_size" Class="row" Slot.Fill="1"/>
                                </HBox>
                                <HBox Spacing="12">
                                    <Label Class="eyebrow" Text="@details.disk" Width="84"/>
                                    <Label Name="d_disk" Class="hint" Slot.Fill="1"/>
                                </HBox>
                                <HBox Spacing="12">
                                    <Label Class="eyebrow" Text="@details.origin" Width="84"/>
                                    <Label Name="d_origin" Class="hint" Wrap="true" Slot.Fill="1"/>
                                </HBox>
                                <HBox Spacing="12">
                                    <Label Class="eyebrow" Text="@details.path" Width="84"/>
                                    <Label Name="d_path" Class="path" Wrap="true" Slot.Fill="1"/>
                                </HBox>

                                <Separator/>

                                <!-- what the package is -->
                                <Label Class="eyebrow" Text="@details.summary"/>
                                <Label Name="d_summary" Class="row" Text="" Wrap="true"/>

                                <Separator/>

                                <!-- the removal: what is ticked, and what the
                                     package takes with it -->
                                <Label Class="eyebrow" Text="@details.removal"/>
                                <Label Name="d_freed" Class="number" Text=""/>
                                <Label Class="hint" Text="@details.freed.hint" Wrap="true"/>
                                <Label Name="d_checked" Class="hint" Text="" Wrap="true"/>
                            </VBox>
                        </Border>
                    </VBox>
                </ScrollBox>
            </Splitter>

            <!-- the actions of the list. They are a bar of their own under the
                 three panels; the table can then reach the bottom of its
                 column without leaving a gap under it -->
            <Border Class="card" Padding="10,8,12,8" Slot.Padding="12,8,12,0">
                <HBox Spacing="10">
                    <Button Name="select_all" Text="@action.select_all" Style="Flat" Class="quiet"
                            OnClicked="app.select.all"/>
                    <!-- The ticked packages are a view of their own,
                         not a kind of package. The switch opens it
                         and then becomes the way back to all
                         packages, so the state of the table is
                         always one press away. -->
                    <Button Name="selected_view" Text="@filter.selected" Style="Flat" Class="quiet"
                            OnClicked="app.selected.view" Slot.VAlign="Center"
                            Tooltip="@filter.selected.tip"/>
                    <Label Name="view_note" Class="hint" Text="@filter.paused" Slot.VAlign="Center"
                           Visibility="Collapsed"/>
                    <Label Name="sel_count" Class="count" Text="" Slot.VAlign="Center"/>
                    <Spacer Slot.Fill="1"/>
                    <Button Name="clear_checked" Text="@action.clear" Style="Flat" Class="quiet"
                            OnClicked="app.clear.checked" Visibility="Collapsed"/>
                    <ProgressBar Name="progress" Width="180" Value="0" Visibility="Collapsed"/>
                    <Button Name="remove" Text="@action.remove" Style="Primary" Class="danger"
                            OnClicked="app.remove" Slot.Padding="18,8,18,8"/>
                </HBox>
            </Border>

            <Separator/>
            <!-- no surface of its own: the bar of the status sits on the window -->
            <Border Background="#00000000" Padding="12,7">
                <HBox Spacing="12">
                    <Label Name="status" Class="row" Text="@status.loading" Wrap="true" Slot.Fill="1"/>
                    <Label Name="counts" Class="count" Text="" Slot.HAlign="Right"/>
                </HBox>
            </Border>
        </VBox>

        <!-- Old kernels: how many of the newest each flavour keeps, and a box
             on every line so that any kernel the user needs stays -->
        <Overlay Name="kernels_root" Visibility="Collapsed">
            <Border Name="kernels_scrim" Background="#05060A99" Slot.HAlign="Fill" Slot.VAlign="Fill"/>
            <Border Name="kernels_dialog" Class="dialog" Width="640" Padding="22"
                    Appear="Zoom" Slot.HAlign="Center" Slot.VAlign="Center">
                <VBox Spacing="12">
                    <HBox Spacing="12">
                        <Border Class="badge" Width="46" Height="46">
                            <Label Class="badge-text" TextSize="19" Text="&#9881;"
                                   Slot.HAlign="Center" Slot.VAlign="Center"/>
                        </Border>
                        <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                            <Label Class="title" TextSize="20" Text="@kernels.title" Wrap="true"/>
                            <Label Class="row" Text="@kernels.intro" Wrap="true"/>
                        </VBox>
                    </HBox>
                    <!-- Only the list scrolls. The exact sentence and the
                         commands stay in view: the user must be able to read
                         what will be removed without hunting for it. -->
                    <ScrollBox Name="kernels_content" MaxHeight="430">
                        <VBox Spacing="10">
                            <Label Name="kernel_note" Class="hint" Text="" Wrap="true"/>
                            <HBox Spacing="8">
                                <Label Class="row" Text="@kernels.keep" Slot.VAlign="Center"/>
                                <SpinBox Name="kernel_keep" Min="0" Max="20" Step="1" Decimals="0"
                                         Width="92" OnChanged="app.kernels.keep"/>
                                <Label Class="hint" Text="@kernels.keep.hint" Wrap="true"
                                       Slot.Fill="1" Slot.VAlign="Center"/>
                            </HBox>
                            <VBox Name="kernel_list" Spacing="4"/>
                            <Label Name="kernel_no" Class="hint" Text="@kernels.no_kernels" Wrap="true"/>
                        </VBox>
                    </ScrollBox>
                    <Separator/>
                    <Label Class="eyebrow" Text="@kernels.exactly"/>
                    <Label Name="kernel_summary" Class="row" Text="" Wrap="true"/>
                    <Button Name="kernel_show_cmd" Text="@confirm.show_command" Style="Flat" Class="quiet"
                            OnClicked="app.kernels.cmd" Slot.HAlign="Right"/>
                    <Border Name="kernel_cmd_panel" Class="code" Padding="10" Visibility="Collapsed">
                        <ScrollBox Name="kernel_cmd_box" MaxHeight="110">
                            <VBox Spacing="3">
                                <Label Name="kernel_cmd" Class="path" Text="" Wrap="true"
                                       Font="monospace" Selectable="true"/>
                            </VBox>
                        </ScrollBox>
                    </Border>
                    <HBox Spacing="8">
                        <Label Name="kernel_status" Class="hint" Text="" Wrap="true" Slot.Fill="1"
                               Slot.VAlign="Center"/>
                        <Button Name="kernel_cancel" Text="@confirm.cancel" Style="Flat" Class="quiet"
                                OnClicked="app.kernels.cancel"/>
                        <Button Name="kernel_ok" Text="@kernels.clean" Style="Primary" Class="danger"
                                OnClicked="app.kernels.ok" Slot.Padding="18,8,18,8"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>

        <!-- Clean orphans: every package named exactly, with a box on every
             line so that anything the user needs stays -->
        <Overlay Name="orphans_root" Visibility="Collapsed">
            <Border Name="orphans_scrim" Background="#05060A99" Slot.HAlign="Fill" Slot.VAlign="Fill"/>
            <Border Name="orphans_dialog" Class="dialog" Width="680" Padding="22"
                    Appear="Zoom" Slot.HAlign="Center" Slot.VAlign="Center">
                <VBox Spacing="12">
                    <HBox Spacing="12">
                        <Border Class="badge" Width="46" Height="46">
                            <Label Class="badge-text" TextSize="19" Text="&#9881;"
                                   Slot.HAlign="Center" Slot.VAlign="Center"/>
                        </Border>
                        <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                            <Label Class="title" TextSize="20" Text="@orphans.title" Wrap="true"/>
                            <Label Class="row" Text="@orphans.intro" Wrap="true"/>
                        </VBox>
                    </HBox>
                    <!-- Everything above the buttons scrolls as one piece. The
                         buttons stay outside: a long list, or a small window,
                         can never push Clean and Cancel out of sight. -->
                    <ScrollBox Name="orphans_content" MaxHeight="380">
                        <VBox Spacing="10">
                            <HBox Name="orphan_scan_row" Spacing="10" Slot.VAlign="Center"
                                  Visibility="Collapsed">
                                <Label Name="orphan_spin" Class="title" TextSize="42" Text="⠋"
                                       Slot.VAlign="Center"/>
                                <Label Name="orphan_scan" Class="row" Text="" Wrap="true"
                                       Slot.VAlign="Center"/>
                            </HBox>
                            <Label Name="orphan_note" Class="hint" Text="" Wrap="true"/>
                            <VBox Name="orphan_list" Spacing="4"/>
                            <Label Name="orphan_no" Class="hint" Text="@orphans.no_orphans" Wrap="true"/>
                            <Separator/>
                            <HBox Spacing="8">
                                <Label Class="eyebrow" Text="@orphans.exactly" Slot.Fill="1"
                                       Slot.VAlign="Center"/>
                                <Button Name="orphan_all" Text="@orphans.select_all" Style="Flat"
                                        Class="quiet" OnClicked="app.orphans.all"/>
                            </HBox>
                            <Label Name="orphan_summary" Class="row" Text="" Wrap="true"/>
                            <Button Name="orphan_show_cmd" Text="@confirm.show_command" Style="Flat"
                                    Class="quiet" OnClicked="app.orphans.cmd" Slot.HAlign="Right"/>
                            <Border Name="orphan_cmd_panel" Class="code" Padding="10"
                                    Visibility="Collapsed">
                                <ScrollBox Name="orphan_cmd_box" MaxHeight="110">
                                    <VBox Spacing="3">
                                        <Label Name="orphan_cmd" Class="path" Text="" Wrap="true"
                                               Font="monospace" Selectable="true"/>
                                    </VBox>
                                </ScrollBox>
                            </Border>
                        </VBox>
                    </ScrollBox>
                    <HBox Spacing="8">
                        <Label Name="orphan_status" Class="hint" Text="" Wrap="true" Slot.Fill="1"
                               Slot.VAlign="Center"/>
                        <Button Name="orphan_cancel" Text="@confirm.cancel" Style="Flat" Class="quiet"
                                OnClicked="app.orphans.cancel"/>
                        <Button Name="orphan_ok" Text="@orphans.clean" Style="Primary" Class="danger"
                                OnClicked="app.orphans.ok" Slot.Padding="18,8,18,8"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>

        <!-- The log of what this program removed: one line per operation,
             newest first, with the package manager, the packages and the
             reason of a failure. -->
        <Overlay Name="history_root" Visibility="Collapsed">
            <Border Name="history_scrim" Background="#05060A99" Slot.HAlign="Fill" Slot.VAlign="Fill"/>
            <Border Name="history_dialog" Class="dialog" Width="760" Padding="22"
                    Appear="Zoom" Slot.HAlign="Center" Slot.VAlign="Center">
                <VBox Spacing="12">
                    <HBox Spacing="12">
                        <Border Class="badge" Width="46" Height="46">
                            <Label Class="badge-text" TextSize="19" Text="&#9776;"
                                   Slot.HAlign="Center" Slot.VAlign="Center"/>
                        </Border>
                        <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                            <Label Class="title" TextSize="20" Text="@history.title" Wrap="true"/>
                        </VBox>
                    </HBox>
                    <ScrollBox Name="history_content" MaxHeight="420">
                        <VBox Spacing="8">
                            <VBox Name="history_list" Spacing="6"/>
                            <Label Name="history_no" Class="hint" Text="@history.empty" Wrap="true"
                                   Visibility="Collapsed"/>
                        </VBox>
                    </ScrollBox>
                    <HBox Spacing="8">
                        <Label Slot.Fill="1" Text=""/>
                        <Button Name="history_clear" Text="@history.clear" Style="Flat" Class="quiet"
                                OnClicked="app.history.clear"/>
                        <Button Name="history_close" Text="@confirm.cancel" Style="Flat" Class="quiet"
                                OnClicked="app.history.cancel"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>

        <!-- One popup with all thirty languages, in six columns -->
        <Overlay Name="lang_root" Visibility="Collapsed">
            <Border Name="lang_scrim" Background="#05060A99" Slot.HAlign="Fill" Slot.VAlign="Fill"/>
            <Border Name="lang_dialog" Class="dialog" Width="960" Padding="14"
                    Appear="Zoom" Slot.HAlign="Center" Slot.VAlign="Center">
                <VBox Spacing="6">
                    <Label Class="title" TextSize="20" Text="@settings.title" Wrap="true"/>
                    <Label Class="eyebrow" Text="@toolbar.lang.tip" Slot.Padding="2,0,2,2"/>
                    <HBox Name="lang_columns" Spacing="4"/>
                    <Separator/>
                    <Label Class="eyebrow" Text="@settings.display" Slot.Padding="2,0,2,2"/>
                    <HBox Spacing="12">
                        <Button Name="backend_vulkan" Text="@settings.backend.vulkan" Style="Flat"
                                Class="quiet" OnClicked="app.backend.vulkan" Width="240"/>
                        <Button Name="backend_opengl" Text="@settings.backend.opengl" Style="Flat"
                                Class="quiet" OnClicked="app.backend.opengl" Width="240"/>
                        <Label Slot.Fill="1" Text=""/>
                    </HBox>
                    <Label Class="hint" Text="@settings.restart" Wrap="true"/>
                    <Separator/>
                    <Label Class="eyebrow" Text="@settings.backdrop" Slot.Padding="2,0,2,2"/>
                    <HBox Spacing="12">
                        <Button Name="backdrop_wallpaper" Text="@settings.backdrop.wallpaper" Style="Flat"
                                Class="quiet" OnClicked="app.backdrop.wallpaper" Width="240"/>
                        <Button Name="backdrop_desktop" Text="@settings.backdrop.desktop" Style="Flat"
                                Class="quiet" OnClicked="app.backdrop.desktop" Width="240"/>
                        <Label Slot.Fill="1" Text=""/>
                    </HBox>
                    <Separator/>
                    <Label Class="eyebrow" Text="@about.title" Slot.Padding="2,0,2,2"/>
                    <VBox Name="about_box" Spacing="0">
                        <Label Name="about_developer" Class="hint" Wrap="true"/>
                        <Label Name="about_version" Class="hint" Wrap="true"/>
                        <Label Name="about_website" Class="hint" Wrap="true"/>
                        <Label Name="about_repository" Class="hint" Wrap="true"/>
                        <Label Name="about_license" Class="hint" Wrap="true"/>
                    </VBox>
                    <HBox Spacing="8">
                        <Label Slot.Fill="1" Text=""/>
                        <Button Name="lang_close" Text="@confirm.cancel" Style="Flat" Class="quiet"
                                OnClicked="app.lang.cancel"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>

        <!-- the question before removing anything -->
        <Overlay Name="confirm_root" Visibility="Collapsed">
            <Border Name="scrim" Background="#05060A99" Slot.HAlign="Fill" Slot.VAlign="Fill"/>
            <Border Name="dialog" Class="dialog" Width="620" Padding="22"
                    Appear="Zoom" Slot.HAlign="Center" Slot.VAlign="Center">
                <VBox Spacing="12">
                    <!-- The warning can be many lines long. Keep the content scrollable
                         so the footer buttons never move outside the window. -->
                    <ScrollBox Name="confirm_content" MaxHeight="600">
                        <VBox Spacing="12">
                            <HBox Spacing="12">
                                <Border Name="confirm_badge" Class="badge" Width="46" Height="46">
                                    <Label Name="confirm_badge_text" Class="badge-text danger-badge-text" TextSize="19" Text="!"
                                           Slot.HAlign="Center" Slot.VAlign="Center"/>
                                </Border>
                                <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                                    <Label Name="confirm_title" Class="title" TextSize="20" Text="@confirm.title" Wrap="true"/>
                                    <Label Name="confirm_body" Class="row" Text="" Wrap="true"/>
                                </VBox>
                            </HBox>
                            <!-- A package whose size is unknown has no
                                 estimate to show: the row would read
                                 "Frees about" and then nothing. -->
                            <HBox Name="confirm_freed_row" Spacing="8">
                                <Label Class="eyebrow" Text="@confirm.frees.label" Slot.VAlign="Center"/>
                                <Label Name="confirm_freed" Class="number" Text=""/>
                            </HBox>
                            <Separator/>
                            <Label Name="confirm_selected" Class="eyebrow" Text="@confirm.selected"/>
                            <ScrollBox Name="confirm_sim_box" MaxHeight="120">
                                <VBox Spacing="3">
                                    <Label Name="confirm_sim" Class="row" Text="" Wrap="true"/>
                                </VBox>
                            </ScrollBox>
                            <Border Name="confirm_warn_box" Class="danger-badge" Padding="10,8,10,8"
                                    Visibility="Collapsed">
                                <Label Name="confirm_warn" Class="danger-badge-text" Text="" Wrap="true"/>
                            </Border>
                            <!-- the command is the truth of the operation, but
                                 it is not the first thing a person needs to
                                 read: it waits behind its own button -->
                            <Button Name="confirm_show_cmd" Text="@confirm.show_command" Style="Flat" Class="quiet"
                                    OnClicked="app.confirm.cmd" Slot.HAlign="Right"/>
                            <Border Name="confirm_cmd_panel" Class="code" Padding="10" Visibility="Collapsed">
                                <ScrollBox Name="confirm_cmd_box" MaxHeight="140">
                                    <VBox Spacing="3">
                                        <Label Name="confirm_cmd" Class="path" Text="" Wrap="true" Font="monospace"
                                           Selectable="true"/>
                                    </VBox>
                                </ScrollBox>
                            </Border>
                            <Separator/>
                            <Label Name="confirm_cleanup" Class="eyebrow" Text="@confirm.cleanup"/>
                            <Checkbox Name="confirm_deps" Text="@confirm.deps" OnChanged="app.confirm.deps"/>
                            <Checkbox Name="confirm_purge" Text="@confirm.purge" OnChanged="app.confirm.purge"/>
                            <Label Name="confirm_note" Class="row" Text="@confirm.note" Wrap="true"/>
                        </VBox>
                    </ScrollBox>
                    <HBox Spacing="8">
                        <Spacer Slot.Fill="1"/>
                        <Button Name="confirm_cancel" Text="@confirm.cancel" Style="Flat" Class="quiet"
                                OnClicked="app.confirm.cancel"/>
                        <Button Name="confirm_ok" Text="@confirm.yes" Style="Primary" Class="danger"
                                OnClicked="app.confirm.ok" Slot.Padding="18,8,18,8"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>
    </Overlay>
</Window>
"##;

/// The XML of the window. A window that frosts the desktop needs an ARGB
/// surface; one that paints the wallpaper of the theme inside it is opaque.
/// OpenGL always takes the opaque window: it cannot read what is behind.
pub fn window_xml(transparent: bool) -> String {
    if transparent {
        WINDOW_XML.to_string()
    } else {
        WINDOW_XML.replace("Backdrop=\"Transparent\"", "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backdrop_of_the_window_follows_the_choice() {
        assert!(window_xml(true).contains("Backdrop=\"Transparent\""));
        let opaque = window_xml(false);
        assert!(!opaque.contains("Backdrop="));
        assert!(opaque.contains("<Window"));
    }
}
