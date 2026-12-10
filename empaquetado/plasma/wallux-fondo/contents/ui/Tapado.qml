// ¿Hay una ventana a pantalla completa en esta pantalla, en este escritorio virtual y actividad?
// Si la hay, la escena deja de recibirse y wallux-render no pinta (como «pausar con pantalla
// completa» de Wallpaper Engine). Va en su archivo y se carga aparte: si falta el módulo de tareas
// de Plasma, la escena sigue sin pausa.
import QtQuick
import QtQuick.Window
import org.kde.taskmanager as TaskManager

Item {
    property bool tapado: false
    // Aquí y no en TasksModel: fuera de un Item, `Screen` es siempre la pantalla principal.
    readonly property rect pantalla: Qt.rect(Screen.virtualX, Screen.virtualY, Screen.width, Screen.height)

    TaskManager.VirtualDesktopInfo { id: escritorios }
    TaskManager.ActivityInfo { id: actividades }

    TaskManager.TasksModel {
        id: tareas
        filterByScreen: true
        screenGeometry: pantalla
        filterByVirtualDesktop: true
        virtualDesktop: escritorios.currentDesktop
        filterByActivity: true
        activity: actividades.currentActivity
        groupMode: TaskManager.TasksModel.GroupDisabled

        onCountChanged: revisar()
        onDataChanged: revisar()
        Component.onCompleted: revisar()
    }

    function revisar() {
        let hay = false;
        for (let i = 0; i < tareas.count && !hay; i++) {
            const fila = tareas.index(i, 0);
            hay = tareas.data(fila, TaskManager.AbstractTasksModel.IsFullScreen) === true
                && tareas.data(fila, TaskManager.AbstractTasksModel.IsMinimized) !== true;
        }
        tapado = hay;
    }
}
