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

/// The window: toolbar, filters, list, details, status bar and the panel that
/// asks before removing anything.
pub const WINDOW_XML: &str = r##"
<Window Title="@app.title" Width="1280" Height="760" MinWidth="980" MinHeight="620"
        CustomHeader="true" Backdrop="Transparent">
    <Shortcut Keys="Ctrl+F" Action="focus:search"/>
    <Shortcut Keys="Ctrl+R" Action="app.reload"/>
    <Shortcut Keys="F5" Action="app.reload"/>
    <Shortcut Keys="Ctrl+Q" Action="app.quit"/>
    <Shortcut Keys="Escape" Action="app.escape"/>

    <Overlay Name="root">
        <VBox Name="main" Spacing="0">

            <!-- the bar at the top: the title of the window, the search and
                 the buttons of the program. It takes the color of the
                 window: no surface of its own -->
            <HeaderBar Name="header" Buttons="All" Background="false" Title="" TitleAlign="Left">
                <Image Name="brand" Width="22" Height="22" CornerRadius="5" Slot.VAlign="Center"/>
                <Label Name="app_name" Class="title" Text="@app.title" TextSize="15"/>
                <TextInput Name="search" Placeholder="@toolbar.search.ph" Width="280"/>
                <Spacer Slot.Fill="1"/>
                <Button Name="clean" Text="@toolbar.clean" Style="Flat" Class="quiet"
                        OnClicked="app.clean" Tooltip="@toolbar.clean.tip" Slot.HAlign="Right"/>
                <Button Name="reload" Text="@toolbar.reload" Style="Flat" Class="quiet"
                        OnClicked="app.reload" Tooltip="@toolbar.reload.tip" Slot.HAlign="Right"/>
                <!-- a circle of two halves: it opens the list of the themes of Raven -->
                <Button Name="theme" Text="◐" Style="Flat" Class="quiet"
                        OnClicked="app.theme" Tooltip="@toolbar.theme.tip" Slot.HAlign="Right"/>
                <Separator Orientation="Vertical" Height="18" Slot.HAlign="Right"/>
                <Button Name="lang" Text="العربية" Style="Flat" Class="quiet"
                        OnClicked="app.lang" Tooltip="@toolbar.lang.tip" Slot.HAlign="Right"/>
            </HeaderBar>
            <Separator/>

            <!-- the middle: the side bar, the list, the details -->
            <Splitter Name="split" Orientation="Horizontal" Slot.Fill="1" MinPaneSize="150">

                <!-- the side bar: three cards, the way the cards of the
                     details are drawn -->
                <VBox Name="sidebar" Spacing="10" Slot.Fill="1" Slot.Padding="12,10,10,10">
                    <Border Class="card" Padding="10,12,6,12">
                        <VBox Spacing="4">
                            <Label Class="eyebrow" Text="@filter.sources" Slot.Padding="2,0,2,6"/>
                            <ListView Name="sources"/>
                        </VBox>
                    </Border>
                    <Border Class="card" Padding="10,12,6,12">
                        <VBox Spacing="2">
                            <Label Class="eyebrow" Text="@filter.kind" Slot.Padding="2,2,2,6"/>
                            <Checkbox Name="kind_any" Text="@kind.filter.any" Style="Radio" Checked="true" OnChanged="app.kind"/>
                            <Checkbox Name="kind_application" Text="@kind.filter.application" Style="Radio" OnChanged="app.kind"/>
                            <Checkbox Name="kind_driver" Text="@kind.filter.driver" Style="Radio" OnChanged="app.kind"/>
                            <Checkbox Name="kind_library" Text="@kind.filter.library" Style="Radio" OnChanged="app.kind"/>
                            <Checkbox Name="kind_dependency" Text="@kind.filter.dependency" Style="Radio" OnChanged="app.kind"/>
                            <Checkbox Name="kind_essential" Text="@kind.filter.essential" Style="Radio" OnChanged="app.kind"/>
                        </VBox>
                    </Border>
                    <Border Class="card" Padding="10,12,10,12">
                        <VBox Spacing="6">
                            <Checkbox Name="only_checked" Text="@filter.selected" OnChanged="app.only_checked"/>
                            <Button Name="clear_checked" Text="@action.clear" Style="Flat" Class="quiet"
                                    OnClicked="app.clear.checked" Slot.HAlign="Fill"/>
                        </VBox>
                    </Border>
                    <Border Class="card" Padding="10,12,10,12">
                        <VBox Spacing="6">
                            <Label Class="eyebrow" Text="@filter.maintenance" Slot.Padding="2,0,2,0"/>
                            <Button Name="old_kernels" Text="@action.old_kernels" Style="Flat" Class="quiet"
                                    OnClicked="app.clean.kernels" Tooltip="@action.old_kernels.tip"
                                    Slot.HAlign="Fill"/>
                        </VBox>
                    </Border>
                    <Spacer Slot.Fill="1"/>
                </VBox>

                <!-- the list: a card for the table, and under it, apart
                     from it, a card for its actions -->
                <VBox Spacing="8" Slot.Fill="3.5" Slot.Padding="0,10,10,10">
                    <Border Class="card" Slot.Fill="1">
                        <Table Name="table" ShowHeader="true" Striped="true" GridLines="false" Slot.Fill="1">
                            <Column Header="" Width="34" Fill="0" Sortable="false"/>
                            <Column Header="Name" Width="150" Fill="2" Sortable="true"/>
                            <Column Header="Version" Width="94" Fill="1" Sortable="true"/>
                            <Column Header="Source" Width="76" Fill="1" Sortable="true"/>
                            <Column Header="Kind" Width="92" Fill="1" Sortable="true"/>
                            <Column Header="Size" Width="60" Fill="0" Sortable="true"/>
                            <Column Header="Summary" Width="120" Fill="3" Sortable="false"/>
                        </Table>
                    </Border>
                    <Border Class="card" Padding="8,7,10,7">
                        <HBox Spacing="10">
                            <Button Name="select_all" Text="@action.select_all" Style="Flat" Class="quiet"
                                    OnClicked="app.select.all"/>
                            <Separator Orientation="Vertical" Height="18"/>
                            <Button Name="remove" Text="@action.remove" Style="Primary" Class="danger"
                                    OnClicked="app.remove" Slot.Padding="16,7,16,7"/>
                            <Spacer Slot.Fill="1"/>
                            <ProgressBar Name="progress" Width="200" Value="0" Visibility="Collapsed"/>
                        </HBox>
                    </Border>
                </VBox>

                <ScrollBox Name="details_box" Slot.Fill="1.5">
                    <VBox Name="details" Spacing="14" Slot.Padding="14">
                        <Label Class="eyebrow" Text="@details.title"/>

                        <!-- the details of the package that is selected -->
                        <VBox Name="d_body" Spacing="12">

                            <!-- the card of the name, with its mark and its pills -->
                            <Border Class="card" Padding="14">
                                <VBox Spacing="12">
                                    <HBox Spacing="12">
                                        <Border Name="d_badge" Class="badge" Width="48" Height="48">
                                            <Overlay Name="d_badge_box">
                                                <Label Name="d_initial" Class="badge-text" TextSize="19" Text=""
                                                       Slot.HAlign="Center" Slot.VAlign="Center"/>
                                                <Image Name="d_icon" Visibility="Collapsed"
                                                       Slot.HAlign="Center" Slot.VAlign="Center"/>
                                            </Overlay>
                                        </Border>
                                        <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                                            <Label Name="d_name" Class="title" TextSize="19" Text="" Wrap="true"/>
                                            <Label Name="d_flag" Class="hint" Text="" Wrap="true"/>
                                        </VBox>
                                    </HBox>
                                    <HBox Spacing="6">
                                        <Border Class="chip" Padding="7,3,7,3">
                                            <Label Name="d_kind" Class="chip-text" Text=""/>
                                        </Border>
                                        <Border Class="chip" Padding="7,3,7,3">
                                            <Label Name="d_backend" Class="chip-text" Text=""/>
                                        </Border>
                                    </HBox>
                                    <HBox Spacing="6">
                                        <Border Class="chip" Padding="7,3,7,3">
                                            <Label Name="d_scope" Class="chip-text" Text=""/>
                                        </Border>
                                        <Border Class="chip" Padding="7,3,7,3">
                                            <Label Name="d_size" Class="chip-text" Text=""/>
                                        </Border>
                                        <Border Class="chip" Padding="7,3,7,3">
                                            <Label Name="d_version" Class="chip-text" Text=""/>
                                        </Border>
                                    </HBox>
                                </VBox>
                            </Border>

                            <!-- what the package is -->
                            <Border Class="card" Padding="14">
                                <VBox Spacing="8">
                                    <Label Class="eyebrow" Text="@details.summary"/>
                                    <Label Name="d_summary" Class="row" Text="" Wrap="true"/>
                                    <Label Name="d_origin" Class="hint" Text="" Wrap="true"/>
                                    <Label Name="d_disk" Class="hint" Text="" Wrap="true"/>
                                    <Label Name="d_path" Class="path" Text="" Wrap="true"/>
                                </VBox>
                            </Border>

                            <!-- the removal: what is ticked, and nothing else -->
                            <Border Class="card" Padding="14">
                                <VBox Spacing="8">
                                    <Label Name="d_checked" Class="row" Text="" Wrap="true"/>
                                    <Label Class="hint" Text="@details.hint" Wrap="true"/>
                                </VBox>
                            </Border>
                        </VBox>

                        <Label Name="d_none" Class="empty" Text="@details.none" Wrap="true"/>
                    </VBox>
                </ScrollBox>
            </Splitter>

            <Separator/>
            <!-- no surface of its own: the bar of the status sits on the window -->
            <Border Background="#00000000" Padding="12,7">
                <HBox Spacing="12">
                    <Label Name="status" Class="row" Text="@status.loading" Wrap="true" Slot.Fill="1"/>
                    <Label Name="counts" Class="count" Text="" Slot.HAlign="Right"/>
                </HBox>
            </Border>
        </VBox>

        <!-- the question before removing anything -->
        <Overlay Name="confirm_root" Visibility="Collapsed">
            <Border Name="scrim" Background="#05060A99" Slot.HAlign="Fill" Slot.VAlign="Fill"/>
            <Border Name="dialog" Class="dialog" Width="720" Padding="24"
                    Appear="Zoom" Slot.HAlign="Center" Slot.VAlign="Center">
                <VBox Spacing="14">
                    <!-- The warning can be many lines long. Keep the content scrollable
                         so the footer buttons never move outside the window. -->
                    <ScrollBox Name="confirm_content" MaxHeight="620">
                        <VBox Spacing="14">
                            <HBox Spacing="14">
                                <Border Name="confirm_badge" Class="badge" Width="46" Height="46">
                                    <Label Name="confirm_badge_text" Class="badge-text danger-badge-text" TextSize="19" Text="!"
                                           Slot.HAlign="Center" Slot.VAlign="Center"/>
                                </Border>
                                <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                                    <Label Name="confirm_title" Class="title" TextSize="19" Text="@confirm.title" Wrap="true"/>
                                    <Label Name="confirm_body" Class="row" Text="" Wrap="true"/>
                                    <Label Name="confirm_freed" Class="row" Text="" Wrap="true"/>
                                </VBox>
                            </HBox>
                            <Separator/>
                            <Label Class="eyebrow" Text="@confirm.selected"/>
                            <ScrollBox Name="confirm_sim_box" MaxHeight="130">
                                <VBox Spacing="3">
                                    <Label Name="confirm_sim" Class="row" Text="" Wrap="true"/>
                                </VBox>
                            </ScrollBox>
                            <Label Class="eyebrow" Text="@confirm.command"/>
                            <Border Class="code" Padding="12">
                                <ScrollBox Name="confirm_cmd_box" MaxHeight="190">
                                    <VBox Spacing="3">
                                        <Label Name="confirm_cmd" Class="path" Text="" Wrap="true"/>
                                    </VBox>
                                </ScrollBox>
                            </Border>
                            <Label Name="confirm_warn" Class="danger-badge-text" Text="" Wrap="true"
                                   Visibility="Collapsed"/>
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
                                OnClicked="app.confirm.ok" Slot.Padding="16,7,16,7"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>
    </Overlay>
</Window>
"##;
