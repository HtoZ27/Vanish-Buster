//! The dialogs of the window that are built apart from the main XML, so the
//! main layout stays under its recorded ceiling: the cleanup dialog of the
//! leftover folders, and the history dialog with its restore action.

/// The dialog that offers the leftover folders of every application.
pub const ORPHANS_XML: &str = r##"
<Overlay Name="orphans_root" Visibility="Collapsed">
            <Button Name="orphans_scrim" Background="#05060A99" Style="Flat" Slot.HAlign="Fill" Slot.VAlign="Fill"
                    OnClicked="app.orphans.cancel"/>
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
                                <Button Name="orphan_sort" Text="@orphans.sort_size" Style="Flat"
                                        Class="quiet" OnClicked="app.orphans.sort"
                                        Tooltip="@orphans.sort_size.tip"/>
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
"##;

/// The dialog of the history, with the undo of the last cleanup.
pub const HISTORY_XML: &str = r##"
<Overlay Name="history_root" Visibility="Collapsed">
            <Button Name="history_scrim" Background="#05060A99" Style="Flat" Slot.HAlign="Fill" Slot.VAlign="Fill"
                    OnClicked="app.history.cancel"/>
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
                        <Button Name="history_restore" Text="@history.restore" Style="Flat" Class="quiet"
                                OnClicked="app.history.restore" Tooltip="@history.restore.tip"/>
                        <Button Name="history_open_trash" Text="@history.open_trash" Style="Flat"
                                Class="quiet" OnClicked="app.history.open_trash"/>
                        <Button Name="history_clear" Text="@history.clear" Style="Flat" Class="quiet"
                                OnClicked="app.history.clear"/>
                        <Button Name="history_close" Text="@confirm.cancel" Style="Flat" Class="quiet"
                                OnClicked="app.history.cancel"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>
"##;

/// The card that reports the result of an operation, package by package.
pub const RESULT_XML: &str = r##"
<Overlay Name="result_root" Visibility="Collapsed">
            <Button Name="result_scrim" Background="#05060A99" Style="Flat" Slot.HAlign="Fill" Slot.VAlign="Fill"
                    OnClicked="app.result.close"/>
            <Border Name="result_dialog" Class="dialog" Width="640" Padding="22"
                    Appear="Zoom" Slot.HAlign="Center" Slot.VAlign="Center">
                <VBox Spacing="12">
                    <HBox Spacing="12">
                        <Border Class="badge" Width="46" Height="46">
                            <Label Class="badge-text" TextSize="19" Text="&#9776;"
                                   Slot.HAlign="Center" Slot.VAlign="Center"/>
                        </Border>
                        <VBox Slot.Fill="1" Spacing="4" Slot.VAlign="Center">
                            <Label Class="title" TextSize="20" Text="@result.title" Wrap="true"/>
                        </VBox>
                    </HBox>
                    <ScrollBox Name="result_content" MaxHeight="380">
                        <VBox Spacing="8">
                            <Label Name="result_body" Class="row" Text="" Wrap="true"/>
                        </VBox>
                    </ScrollBox>
                    <HBox Spacing="8">
                        <Label Slot.Fill="1" Text=""/>
                        <Button Name="result_retry" Text="@result.retry" Style="Flat" Class="quiet"
                                OnClicked="app.result.retry" Visibility="Collapsed"/>
                        <Button Name="result_copy" Text="@result.copy" Style="Flat" Class="quiet"
                                OnClicked="app.result.copy"/>
                        <Button Name="result_history" Text="@action.history" Style="Flat" Class="quiet"
                                OnClicked="app.result.history"/>
                        <Button Name="result_close" Text="@confirm.cancel" Style="Flat" Class="quiet"
                                OnClicked="app.result.close"/>
                    </HBox>
                </VBox>
            </Border>
        </Overlay>
"##;
