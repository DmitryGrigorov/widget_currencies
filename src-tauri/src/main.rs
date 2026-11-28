// В release-сборке не открывать консольное окно (тихий запуск в трей).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    quotes_widget_lib::run()
}
