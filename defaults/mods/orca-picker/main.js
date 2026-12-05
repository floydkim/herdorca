import { View, div } from "gpui-kit";
import { Input, InputState, v_flex } from "gpui-base";
import { closeOverlay, props, run, theme } from "herdr";

export default class OrcaPicker extends View {
  init(_, cx) {
    this.query = "";
    this.input = InputState.new({ placeholder: "Filter Orca worktrees or tabs" });
    this.input.on("change", (_event, cx) => {
      this.query = this.input.value().trim().toLowerCase();
      cx.notify();
    });
    this.input.on("submit", () => {
      const tab = this.rows()[0];
      if (tab) this.open(tab);
    });
    this.input.focus();
  }

  rows() {
    return (props().tabs ?? []).filter(tab =>
      `${tab.worktree_name} ${tab.title}`.toLowerCase().includes(this.query),
    );
  }

  open(tab) {
    closeOverlay(props().overlay);
    run("orca.attach", { id: tab.tab });
  }

  render() {
    const t = theme();
    const rows = this.rows();
    return v_flex().size_full().min_h(0).p(12).gap(8).bg(t.popover).text_color(t.foreground)
      .child(Input.new(this.input).h(34).px(8).bg(t.background))
      .child(v_flex().id("orca-picker-list").flex_1().min_h(0).overflow_y_scroll()
        .when(rows.length === 0, el => el.child(div().p(8).text_color(t.muted)
          .child(props().tabs == null ? "Orca tab list unavailable" : "No matching terminal tabs")))
        .children(rows.map(tab => v_flex().id(tab.tab).flex_shrink_0().p(8).gap(2).cursor_pointer()
          .hover(el => el.bg(t.hover)).on_click(() => this.open(tab))
          .child(div().text_size(13).child(tab.title))
          .child(div().text_size(11).text_color(t.muted).child(tab.worktree_name)))));
  }
}
