// The frame of every window: solid, round, a rose bookmark on the window in
// use and a blossom that closes it. Colours come from the colour scheme.

#include <KDecoration3/DecoratedWindow>
#include <KDecoration3/Decoration>
#include <KDecoration3/DecorationButton>
#include <KDecoration3/DecorationButtonGroup>
#include <KDecoration3/DecorationSettings>
#include <KDecoration3/DecorationShadow>
#include <KPluginFactory>
#include <QPainter>
#include <QPainterPath>
#include <cmath>
#include <numbers>

using namespace KDecoration3;

namespace
{
constexpr qreal Title = 40;
constexpr qreal Radius = 16;
constexpr qreal ButtonSize = 28;
const QColor Rose(0xD9, 0x6C, 0x8A);
const QColor Sakura(0xF2, 0xC4, 0xD8);
const QColor Ink(0x17, 0x17, 0x1B);

QColor mix(const QColor &a, const QColor &b, qreal part)
{
    return QColor::fromRgbF(a.redF() + (b.redF() - a.redF()) * part,
                            a.greenF() + (b.greenF() - a.greenF()) * part,
                            a.blueF() + (b.blueF() - a.blueF()) * part);
}

QPainterPath blossom(const QPointF &middle, qreal size)
{
    QPainterPath path;
    path.setFillRule(Qt::WindingFill);
    for (int petal = 0; petal < 5; ++petal) {
        const qreal turn = petal * 2 * std::numbers::pi / 5;
        path.addEllipse(middle + QPointF(std::sin(turn), -std::cos(turn)) * size * 0.3, size * 0.24, size * 0.24);
    }
    path.addEllipse(middle, size * 0.25, size * 0.25);
    return path.simplified();
}

/// Drawn once and shared by all windows.
std::shared_ptr<DecorationShadow> softShadow(bool active)
{
    static std::shared_ptr<DecorationShadow> kept[2];
    auto &one = kept[active];
    if (!one) {
        constexpr int Reach = 36;
        constexpr int Down = 8;
        constexpr int Side = 2 * (Reach + int(Radius)) + 8;
        QImage image(Side, Side, QImage::Format_ARGB32_Premultiplied);
        image.fill(Qt::transparent);
        QPainter painter(&image);
        painter.setRenderHint(QPainter::Antialiasing);
        painter.setPen(Qt::NoPen);
        // Many faint shapes on top of each other fade like a soft shadow.
        for (int ring = 0; ring < Reach; ++ring) {
            const qreal part = qreal(ring + 1) / Reach;
            painter.setBrush(QColor(10, 10, 20, qRound((active ? 11 : 6) * part)));
            painter.drawRoundedRect(QRectF(image.rect()).adjusted(ring, ring, -ring, -ring), Radius + Reach - ring, Radius + Reach - ring);
        }
        painter.end();
        one = std::make_shared<DecorationShadow>();
        one->setPadding(QMarginsF(Reach, Reach - Down, Reach, Reach + Down));
        one->setInnerShadowRect(QRectF(Side / 2 - 1, Side / 2 - 1, 2, 2));
        one->setShadow(image);
    }
    return one;
}
}

class Button : public DecorationButton
{
    Q_OBJECT
public:
    Button(DecorationButtonType type, Decoration *decoration, QObject *parent)
        : DecorationButton(type, decoration, parent)
    {
        setGeometry(QRectF(0, 0, ButtonSize, ButtonSize));
        auto window = decoration->window();
        auto show = [this, window, type] {
            switch (type) {
            case DecorationButtonType::Close:
                return setVisible(window->isCloseable());
            case DecorationButtonType::Maximize:
                return setVisible(window->isMaximizeable());
            case DecorationButtonType::Minimize:
                return setVisible(window->isMinimizeable());
            case DecorationButtonType::ContextHelp:
                return setVisible(window->providesContextHelp());
            case DecorationButtonType::ApplicationMenu:
                return setVisible(window->hasApplicationMenu());
            default:
                return;
            }
        };
        connect(window, &DecoratedWindow::closeableChanged, this, show);
        connect(window, &DecoratedWindow::maximizeableChanged, this, show);
        connect(window, &DecoratedWindow::minimizeableChanged, this, show);
        connect(window, &DecoratedWindow::hasApplicationMenuChanged, this, show);
        show();
    }

    static DecorationButton *make(DecorationButtonType type, Decoration *decoration, QObject *parent)
    {
        switch (type) {
        case DecorationButtonType::Spacer:
        case DecorationButtonType::Shade:
            return nullptr;
        default:
            return new Button(type, decoration, parent);
        }
    }

    void paint(QPainter *painter, const QRectF &) override
    {
        const auto window = decoration()->window();
        const QColor text = window->color(window->isActive() ? ColorGroup::Active : ColorGroup::Inactive, ColorRole::Foreground);
        const QColor back = window->color(window->isActive() ? ColorGroup::Active : ColorGroup::Inactive, ColorRole::TitleBar);
        const QPointF middle = geometry().center();
        painter->save();
        painter->setRenderHint(QPainter::Antialiasing);
        painter->setPen(Qt::NoPen);
        QColor sign = text;

        if (type() == DecorationButtonType::Close) {
            const bool lively = window->isActive() || isHovered();
            painter->setBrush(isPressed() ? mix(Rose, Ink, 0.25) : isHovered() ? Rose : lively ? Sakura : mix(back, text, 0.2));
            painter->drawPath(blossom(middle, isHovered() ? 30 : 27));
            sign = lively ? Ink : text;
        } else if (isHovered() || isChecked()) {
            painter->setBrush(mix(back, text, isPressed() ? 0.24 : 0.12));
            painter->drawEllipse(middle, 13, 13);
        }

        QPen pen(sign, 1.8, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
        painter->setPen(pen);
        painter->setBrush(Qt::NoBrush);
        painter->translate(middle);
        switch (type()) {
        case DecorationButtonType::Close:
            painter->drawLine(QPointF(-3, -3), QPointF(3, 3));
            painter->drawLine(QPointF(3, -3), QPointF(-3, 3));
            break;
        case DecorationButtonType::Maximize:
            if (window->isMaximized()) {
                painter->drawRoundedRect(QRectF(-5, -2.5, 7.5, 7.5), 2, 2);
                painter->drawPolyline(QPolygonF{{-2, -5}, {5, -5}, {5, 2}});
            } else {
                painter->drawRoundedRect(QRectF(-4.75, -4.75, 9.5, 9.5), 3, 3);
            }
            break;
        case DecorationButtonType::Minimize:
            painter->drawLine(QPointF(-5, 0), QPointF(5, 0));
            break;
        case DecorationButtonType::KeepAbove:
            painter->drawPolyline(QPolygonF{{-4.5, 2}, {0, -2.5}, {4.5, 2}});
            break;
        case DecorationButtonType::KeepBelow:
            painter->drawPolyline(QPolygonF{{-4.5, -2}, {0, 2.5}, {4.5, -2}});
            break;
        case DecorationButtonType::OnAllDesktops:
            painter->setBrush(sign);
            painter->drawEllipse(QPointF(), 2.5, 2.5);
            break;
        case DecorationButtonType::ContextHelp: {
            QFont font = decoration()->settings()->font();
            font.setBold(true);
            painter->setFont(font);
            painter->drawText(QRectF(-14, -14, 28, 28), Qt::AlignCenter, QStringLiteral("?"));
            break;
        }
        case DecorationButtonType::Menu:
            window->icon().paint(painter, QRect(-9, -9, 18, 18));
            break;
        default: // the menu of the app, and any button KDE adds later
            for (const qreal y : {-4.0, 0.0, 4.0}) {
                painter->drawLine(QPointF(-5, y), QPointF(5, y));
            }
        }
        painter->restore();
    }
};

class Frame : public Decoration
{
    Q_OBJECT
public:
    explicit Frame(QObject *parent = nullptr, const QVariantList &args = {})
        : Decoration(parent, args)
    {
    }

    bool init() override
    {
        m_left = new DecorationButtonGroup(DecorationButtonGroup::Position::Left, this, &Button::make);
        m_right = new DecorationButtonGroup(DecorationButtonGroup::Position::Right, this, &Button::make);
        for (auto group : {m_left, m_right}) {
            group->setSpacing(4);
            connect(group, &DecorationButtonGroup::geometryChanged, this, &Frame::place);
        }
        const auto w = window();
        connect(w, &DecoratedWindow::widthChanged, this, &Frame::place);
        connect(w, &DecoratedWindow::maximizedChanged, this, &Frame::shape);
        connect(w, &DecoratedWindow::maximizedHorizontallyChanged, this, &Frame::shape);
        connect(w, &DecoratedWindow::maximizedVerticallyChanged, this, &Frame::shape);
        connect(w, &DecoratedWindow::adjacentScreenEdgesChanged, this, &Frame::shape);
        connect(w, &DecoratedWindow::activeChanged, this, &Frame::shape);
        connect(w, &DecoratedWindow::paletteChanged, this, &Frame::shape);
        connect(w, &DecoratedWindow::captionChanged, this, [this] {
            update(titleBar());
        });
        shape();
        return true;
    }

    void paint(QPainter *painter, const QRectF &repaint) override
    {
        const auto w = window();
        const auto group = w->isActive() ? ColorGroup::Active : ColorGroup::Inactive;
        const QColor back = w->color(group, ColorRole::TitleBar);
        const QColor text = w->color(group, ColorRole::Foreground);
        painter->save();
        painter->setRenderHint(QPainter::Antialiasing);
        painter->setPen(Qt::NoPen);
        painter->setBrush(back);
        const qreal round = radius();
        painter->setClipRect(QRectF(0, 0, size().width(), borderTop()), Qt::IntersectClip);
        painter->drawRoundedRect(QRectF(0, 0, size().width(), borderTop() + round), round, round);

        const qreal left = m_left->buttons().isEmpty() ? 0 : m_left->geometry().right();
        // The bookmark: hangs from the top edge, never over the title.
        if (w->isActive()) {
            const qreal x = left + 18;
            painter->setBrush(Rose);
            painter->drawPolygon(QPolygonF{{x, 0}, {x + 10, 0}, {x + 10, 24}, {x + 5, 19}, {x, 24}});
        }
        QFont font = settings()->font();
        font.setWeight(QFont::DemiBold);
        painter->setFont(font);
        painter->setPen(text);
        const QRectF room(left + 40, 0, m_right->geometry().left() - left - 52, Title);
        painter->drawText(room, Qt::AlignVCenter | Qt::AlignLeft | Qt::TextSingleLine,
                          QFontMetricsF(font, painter->device()).elidedText(w->caption(), Qt::ElideMiddle, room.width()));
        painter->restore();
        m_left->paint(painter, repaint);
        m_right->paint(painter, repaint);
    }

private:
    qreal radius() const
    {
        const auto w = window();
        // Square where the window touches the screen on all sides.
        return w->isMaximized() ? 0 : Radius;
    }

    void shape()
    {
        const auto w = window();
        const qreal round = radius();
        const auto group = w->isActive() ? ColorGroup::Active : ColorGroup::Inactive;
        const QColor line = mix(w->color(group, ColorRole::TitleBar), w->color(group, ColorRole::Foreground), w->isActive() ? 0.22 : 0.14);
        setBorders(QMarginsF(0, Title, 0, 0));
        const qreal grab = w->isMaximized() ? 0 : 6;
        setResizeOnlyBorders(QMarginsF(grab, 0, grab, grab));
        setBorderRadius(BorderRadius(0, 0, round, round));
        setBorderOutline(round > 0 ? BorderOutline(1, line, BorderRadius(round)) : BorderOutline());
        setShadow(round > 0 ? softShadow(w->isActive()) : nullptr);
        setOpaque(round == 0);
        place();
        update();
    }

    void place()
    {
        const qreal width = window()->width();
        setTitleBar(QRectF(0, 0, width, Title));
        const qreal top = (Title - ButtonSize) / 2;
        // On a full screen the outermost button reaches the corner.
        const qreal side = radius() > 0 ? 10 : 6;
        m_left->setPos(QPointF(side, top));
        m_right->setPos(QPointF(width - side - m_right->geometry().width(), top));
        update();
    }

    DecorationButtonGroup *m_left = nullptr;
    DecorationButtonGroup *m_right = nullptr;
};

K_PLUGIN_FACTORY_WITH_JSON(LyfeWindowsFactory, "metadata.json", registerPlugin<Frame>();)

#include "decoration.moc"
