import QtQuick

Canvas {
    property color color
    anchors.fill: parent
    onColorChanged: requestPaint()
    onPaint: {
        const c = getContext("2d");
        c.reset();
        c.strokeStyle = color;
        c.lineWidth = 2;
        c.lineCap = c.lineJoin = "round";
        c.moveTo(width * 0.26, height * 0.52);
        c.lineTo(width * 0.44, height * 0.7);
        c.lineTo(width * 0.75, height * 0.32);
        c.stroke();
    }
}
