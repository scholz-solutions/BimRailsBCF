use bimrails_bcf_derive::Bcf;

use crate::Data;

/// A view of the models: the camera, what is visible, and a picture.
///
/// BCF does not allow programs to change a viewpoint that others already have, because comments
/// refer to it. Add a new one with another GUID instead.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
#[bcf(resource)]
pub struct Viewpoint {
    /// Identifier of the viewpoint.
    #[bcf(path = "@Guid", format = "guid", required)]
    pub guid: Option<String>,
    /// A picture of the view, as PNG or JPEG.
    #[bcf(path = "Snapshot", json = "snapshot/snapshot_data")]
    pub snapshot: Option<Data>,
    /// Number for sorting the viewpoints of a topic.
    #[bcf(path = "Index", format = "integer")]
    pub index: Option<String>,
    /// The components that are selected or highlighted.
    #[bcf(
        path = "VisualizationInfo/Components/Selection/Component",
        json = "components/selection"
    )]
    pub selection: Vec<Component>,
    /// Which components are visible.
    #[bcf(
        path = "VisualizationInfo/Components/.",
        json = "components/visibility"
    )]
    pub visibility: Option<Visibility>,
    /// The components that have another color than in the model.
    #[bcf(
        path = "VisualizationInfo/Components/Coloring/Color",
        json = "components/coloring"
    )]
    pub coloring: Vec<Coloring>,
    /// The camera.
    #[bcf(
        path = "VisualizationInfo/*",
        json = "*",
        required = "3.0 +selection | 3.0 +visibility | 3.0 +coloring | 3.0 +lines | 3.0 +clipping_planes | 3.0 +bitmaps"
    )]
    pub camera: Option<Camera>,
    /// Lines that are drawn into the model, e.g. to mark something.
    #[bcf(path = "VisualizationInfo/Lines/Line")]
    pub lines: Vec<Line>,
    /// Planes that cut off a part of the model.
    #[bcf(path = "VisualizationInfo/ClippingPlanes/ClippingPlane")]
    pub clipping_planes: Vec<ClippingPlane>,
    /// Images that are placed in the model.
    #[bcf(path = "2.1: VisualizationInfo/Bitmap | VisualizationInfo/Bitmaps/Bitmap")]
    pub bitmaps: Vec<Bitmap>,
}

/// Which components are visible in a viewpoint.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct Visibility {
    /// Whether all components are visible except for the [`exceptions`](Self::exceptions), or
    /// only these. If missing, `false` in BCF 3.0 and undefined in BCF 2.1.
    #[bcf(path = "Visibility/@DefaultVisibility")]
    pub default_visibility: Option<bool>,
    /// The components for which the opposite applies.
    #[bcf(path = "Visibility/Exceptions/Component")]
    pub exceptions: Vec<Component>,
    /// Whether spaces are visible; `false` if missing.
    #[bcf(
        path = "2.1: ViewSetupHints/@SpacesVisible | Visibility/ViewSetupHints/@SpacesVisible",
        json = "view_setup_hints/spaces_visible"
    )]
    pub spaces_visible: Option<bool>,
    /// Whether the boundaries of spaces are visible; `false` if missing.
    #[bcf(
        path = "2.1: ViewSetupHints/@SpaceBoundariesVisible | Visibility/ViewSetupHints/@SpaceBoundariesVisible",
        json = "view_setup_hints/space_boundaries_visible"
    )]
    pub space_boundaries_visible: Option<bool>,
    /// Whether openings are visible; `false` if missing.
    #[bcf(
        path = "2.1: ViewSetupHints/@OpeningsVisible | Visibility/ViewSetupHints/@OpeningsVisible",
        json = "view_setup_hints/openings_visible"
    )]
    pub openings_visible: Option<bool>,
}

/// An object of a model, e.g. a wall.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct Component {
    /// The IFC GUID, e.g. `2O2Fr$t4X7Zf8NOew3FNr2`.
    #[bcf(path = "@IfcGuid", format = "ifc_guid")]
    pub ifc_guid: Option<String>,
    /// Name of the program that the object comes from.
    #[bcf(path = "OriginatingSystem")]
    pub originating_system: Option<String>,
    /// Identifier of the object in this program.
    #[bcf(path = "AuthoringToolId")]
    pub authoring_tool_id: Option<String>,
}

/// Components with the same color.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct Coloring {
    /// The color as red, green and blue in hexadecimal digits, e.g. `FF0000`. Two more digits in
    /// front are for the transparency, e.g. `80FF0000`.
    #[bcf(path = "@Color", format = "2.1: upper_color | color", required = "3.0")]
    pub color: Option<String>,
    /// The components.
    #[bcf(path = "2.1: Component | Components/Component", required)]
    pub components: Vec<Component>,
}

/// The camera of a viewpoint.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Bcf)]
pub enum Camera {
    /// A camera whose view has the same size at any distance.
    #[bcf(path = "OrthogonalCamera", json = "orthogonal_camera")]
    Orthogonal(OrthogonalCamera),
    /// A camera like the human eye, for which distant objects are smaller.
    #[bcf(path = "PerspectiveCamera", json = "perspective_camera")]
    Perspective(PerspectiveCamera),
}

/// A camera whose view has the same size at any distance.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct OrthogonalCamera {
    /// Where the camera is.
    #[bcf(path = "CameraViewPoint", required)]
    pub camera_view_point: Option<Point>,
    /// Where it looks.
    #[bcf(path = "CameraDirection", required)]
    pub camera_direction: Option<Direction>,
    /// Which direction is up in the view.
    #[bcf(path = "CameraUpVector", required)]
    pub camera_up_vector: Option<Direction>,
    /// The height of the view in metres.
    #[bcf(path = "ViewToWorldScale", format = "number", required)]
    pub view_to_world_scale: Option<String>,
    /// The width of the view divided by its height.
    #[bcf(
        path = "AspectRatio",
        format = "positive",
        required = "3.0",
        forbidden = "2.1"
    )]
    pub aspect_ratio: Option<String>,
}

/// A camera like the human eye, for which distant objects are smaller.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct PerspectiveCamera {
    /// Where the camera is.
    #[bcf(path = "CameraViewPoint", required)]
    pub camera_view_point: Option<Point>,
    /// Where it looks.
    #[bcf(path = "CameraDirection", required)]
    pub camera_direction: Option<Direction>,
    /// Which direction is up in the view.
    #[bcf(path = "CameraUpVector", required)]
    pub camera_up_vector: Option<Direction>,
    /// The angle of the view in degrees: the vertical one in BCF 3.0, and the horizontal one in
    /// BCF 2.1, which only allows 45 to 60.
    #[bcf(path = "FieldOfView", format = "2.1: narrow_angle | angle", required)]
    pub field_of_view: Option<String>,
    /// The width of the view divided by its height.
    #[bcf(
        path = "AspectRatio",
        format = "positive",
        required = "3.0",
        forbidden = "2.1"
    )]
    pub aspect_ratio: Option<String>,
}

/// A point in the coordinates of the model, in metres.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct Point {
    /// The first coordinate.
    #[bcf(path = "X", format = "number", required)]
    pub x: Option<String>,
    /// The second coordinate.
    #[bcf(path = "Y", format = "number", required)]
    pub y: Option<String>,
    /// The third coordinate, the height.
    #[bcf(path = "Z", format = "number", required)]
    pub z: Option<String>,
}

/// A direction in the coordinates of the model.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct Direction {
    /// The first coordinate.
    #[bcf(path = "X", format = "number", required)]
    pub x: Option<String>,
    /// The second coordinate.
    #[bcf(path = "Y", format = "number", required)]
    pub y: Option<String>,
    /// The third coordinate, the height.
    #[bcf(path = "Z", format = "number", required)]
    pub z: Option<String>,
}

/// A line in the model.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct Line {
    /// Where it starts.
    #[bcf(path = "StartPoint", required)]
    pub start_point: Option<Point>,
    /// Where it ends.
    #[bcf(path = "EndPoint", required)]
    pub end_point: Option<Point>,
}

/// A plane that cuts off a part of the model.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct ClippingPlane {
    /// A point on the plane.
    #[bcf(path = "Location", required)]
    pub location: Option<Point>,
    /// The direction from the plane to the part that is cut off.
    #[bcf(path = "Direction", required)]
    pub direction: Option<Direction>,
}

/// An image that is placed in the model.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Bcf)]
pub struct Bitmap {
    /// The image, as PNG or JPEG.
    #[bcf(path = "Reference", json = "bitmap_data", required)]
    pub image: Option<Data>,
    /// Where the centre of the image is.
    #[bcf(path = "Location", required)]
    pub location: Option<Point>,
    /// The direction that the image faces.
    #[bcf(path = "Normal", required)]
    pub normal: Option<Direction>,
    /// Which direction is up in the image.
    #[bcf(path = "Up", required)]
    pub up: Option<Direction>,
    /// The height of the image in the model, in metres.
    #[bcf(path = "Height", format = "number", required)]
    pub height: Option<String>,
}
