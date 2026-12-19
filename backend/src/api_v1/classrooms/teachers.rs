/*
    This program has been developed by students from the bachelor Computer Science at
    Utrecht University within the Software Project course.
    © Copyright Utrecht University (Department of Information and Computing Sciences)
*/
use crate::db::classrooms::{
    add_classroom, add_lesson, check_tree_in_classroom, generate_random_code,
    get_all_classrooms_from_owner_id, get_classroom_count_from_owner_id,
    get_classroom_join_code_from_id, get_classroom_metadata_from_id, get_classroom_owner_from_id,
    get_lessons_with_tree_ids_from_classroom, retrieve_classroom_card_usage_by_tree,
    retrieve_classroom_usage_sessions_by_tree,
};
use crate::errors::ApiError;
use crate::get_connection;
use crate::structs::Validated;
use crate::structs::classrooms::{
    ClassroomAddData, ClassroomGeneratedData, ClassroomListResponse, ClassroomTeacherDashboardData,
    ExportMetadata, FileMetadata, LessonAddData,
};
use crate::structs::session::Session;
use crate::structs::users::AccountType;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};

use crate::db::cards::retrieve_full_card_data_of_tree;
use crate::db::trees::{retrieve_all_tree_data, verify_tree_accessible_by_user};
use crate::structs::pagination::OptionalPaginationOptions;
use axum::body::Body;
use axum::extract::Path;
use axum::http::header;
use axum::response::Response;
use axum::{Extension, Json};
use axum_extra::extract::Query;
use sqlx::{PgExecutor, PgPool};
use tempfile::NamedTempFile;
use tokio::fs::File as TokioFile;
use tokio_util::io::ReaderStream;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

#[utoipa::path(
    post,
    path = "",
    context_path = "/api/v1/classrooms",
    request_body = ClassroomAddData,
    responses(
        (status = 200, description = "Successfully added new classroom.", body = ClassroomGeneratedData),
        (status = 401, description = ApiError::MissingAuthentication.to_string()),
        (status = 500, description = "Internal server error."),
    ),
    params(
        ("session" = Session, Cookie)
    )
)]
/// Adds a classroom to the database.
///
/// # Arguments
/// `session` - The session cookie of the user.
///
/// `classroom_add_data` - The data used to create the classroom, as [`ClassroomAddData`].
///
/// # Returns
/// The id assigned to the new classroom and the generated join code in a [`ClassroomGeneratedData`].
///
/// # Errors
/// Returns [`MissingAuthentication`](ApiError::MissingAuthentication) if the user isn't logged in.
///
/// Returns [`InvalidDataFound`](ApiError::InvalidDataFound) if the user's data in the database is
/// invalid or corrupted.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub(super) async fn add_new_classroom(
    session: Session,
    Extension(db): Extension<PgPool>,
    Json(classroom_add_data): Json<ClassroomAddData>,
) -> Result<Json<ClassroomGeneratedData>, ApiError> {
    classroom_add_data.validate_inputs()?;
    let join_code = generate_random_code(get_connection!(db)).await?;

    let id = add_classroom(&db, &classroom_add_data, session.user_id, &join_code).await?;

    Ok(Json(ClassroomGeneratedData { id, join_code }))
}

#[utoipa::path(
    get,
    path = "/teacher/list",
    context_path = "/api/v1/classrooms",
    responses(
        (status = 200, description = "Successfully retrieved all classrooms", body = ClassroomListResponse),
        (status = 401, description = ApiError::MissingAuthentication.to_string()),
        (status = 403, description = ApiError::NoPermission.to_string()),
        (status = 500, description = "Internal server error."),
    ),
    params(
        ("session" = Session, Cookie),
        ("page" = OptionalPaginationOptions, Query),
    )
)]
/// Get the list of all classrooms a teacher has access to.
///
/// # Arguments
/// `session` - The session cookie of the user.
///
/// `page` - The requested page, given as [`OptionalPaginationOptions`] through a query.
///
/// # Returns
/// All the user's classrooms and the number of classrooms as [`ClassroomListResponse`].
///
/// # Errors
/// Returns [`MissingUser`](ApiError::MissingUser) if the given user id does not exist.
///
/// Returns [`MissingAuthentication`](ApiError::MissingAuthentication) if the user isn't logged in.
///
/// Returns [`DatabaseMemoryCap`](ApiError::DatabaseMemoryCap) if the limit on the database memory disallows the classroom count.
///
/// Returns [`InvalidDataFound`](ApiError::InvalidDataFound) if the user's data in the database is
/// invalid or corrupted.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub(super) async fn get_all_classrooms_as_teacher(
    session: Session,
    Extension(db): Extension<PgPool>,
    Query(page): Query<OptionalPaginationOptions>,
) -> Result<Json<ClassroomListResponse>, ApiError> {
    let page = page.to_some_with_default(1, 50, 1000, 100)?;

    let mut transaction = db.begin().await?;

    let classroom_count =
        get_classroom_count_from_owner_id(&mut *transaction, session.user_id).await?;
    if classroom_count == 0 {
        return Ok(Json(ClassroomListResponse {
            total_classrooms: 0,
            classrooms: Vec::new(),
        }));
    }

    let classrooms =
        get_all_classrooms_from_owner_id(&mut *transaction, session.user_id, &page).await?;
    transaction.commit().await?;
    let list = ClassroomListResponse {
        total_classrooms: i32::try_from(classroom_count)
            .map_err(|_| ApiError::DatabaseMemoryCap)?,
        classrooms,
    };

    Ok(Json(list))
}

#[utoipa::path(
    get,
    path = "/{classroom_id}/teacher/dashboard",
    context_path = "/api/v1/classrooms",
    responses(
        (status = 200, description = "Successfully retrieved classroom data", body = ClassroomTeacherDashboardData),
        (status = 400, description = "Classroom with given id cannot be found."),
        (status = 401, description = ApiError::MissingAuthentication.to_string()),
        (status = 403, description = ApiError::NoPermission.to_string()),
        (status = 500, description = "Internal server error."),
    ),
    params(
        ("session" = Session, Cookie),
        ("classroom_id" = i32, Path),
    )
)]
/// Retrieves all information necessary to construct the classroom student dashboard on the frontend.
///
/// # Arguments
/// `session` - The session cookie of the teacher.
///
/// `classroom_id` - The classroom id retrieved from the path.
///
/// # Returns
/// Returns a [`ClassroomTeacherDashboardData`] if successful.
///
/// # Errors
/// Returns [`MissingAuthentication`](ApiError::MissingAuthentication) if the user isn't logged in.
///
/// Returns [`InvalidSession`](ApiError::InvalidSession) if the session cannot be retrieved.
///
/// Returns [`NoPermission`](ApiError::NoPermission) if the user cannot view this classroom.
///
/// Returns [`InvalidDataFound`](ApiError::InvalidDataFound) if the user's data in the database is
/// invalid or corrupted.
///
/// May also return a [`DatabaseException`](ApiError::DatabaseException).
pub(super) async fn get_teacher_dashboard(
    session: Session,
    Extension(db): Extension<PgPool>,
    Path(classroom_id): Path<i32>,
) -> Result<Json<ClassroomTeacherDashboardData>, ApiError> {
    verify_classroom_permissions(&db, classroom_id, &session).await?;

    let metadata = get_classroom_metadata_from_id(&db, classroom_id).await?;
    let lessons =
        get_lessons_with_tree_ids_from_classroom(get_connection!(db), classroom_id, Some(&session))
            .await?;
    let join_code = get_classroom_join_code_from_id(&db, classroom_id).await?;

    Ok(Json(ClassroomTeacherDashboardData {
        metadata,
        lessons,
        join_code,
    }))
}

#[utoipa::path(
    post,
    path = "/{classroom_id}/lessons",
    context_path = "/api/v1/classrooms",
    request_body = LessonAddData,
    responses(
        (status = 200, description = "Successfully added new lesson."),
        (status = 400, description = "Classroom with given id cannot be found."),
        (status = 401, description = ApiError::MissingAuthentication.to_string()),
        (status = 403, description = ApiError::NoPermission.to_string()),
        (status = 500, description = "Internal server error."),
    ),
    params(
        ("session" = Session, Cookie),
        ("classroom_id" = i32, Path),
    )
)]
/// Adds a lesson to the database.
///
/// # Arguments
/// `session` - The session cookie of the user.
///
/// `lesson_add_data` - The data for the lesson in the form of [`LessonAddData`].
///
/// `classroom_id` - The id of the classroom to which the lesson needs to belong.
///
/// # Returns
/// The id assigned to the new lesson.
///
/// # Errors
/// Returns [`MissingAuthentication`](ApiError::MissingAuthentication) if the user isn't logged in.
///
/// Returns [`MissingClassroom`](ApiError::MissingClassroom) if the classroom to which the lesson should be added does not exist.
///
/// Returns [`NoPermission`](ApiError::NoPermission) if the user does not have the permission to add lessons to the classroom.
///
/// Returns [`InvalidDataFound`](ApiError::InvalidDataFound) if the user's data in the database is
/// invalid or corrupted.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub(super) async fn add_new_lesson(
    session: Session,
    Extension(db): Extension<PgPool>,
    Path(classroom_id): Path<i32>,
    Json(lesson_add_data): Json<LessonAddData>,
) -> Result<Json<i32>, ApiError> {
    lesson_add_data.validate_inputs()?;
    // Check if the classroom exists and the user is permitted to manage it.
    verify_classroom_permissions(&db, classroom_id, &session).await?;
    let id = add_lesson(get_connection!(db), &lesson_add_data, classroom_id).await?;

    Ok(Json(id))
}

#[utoipa::path(
    get,
    path = "/{classroom_id}/learning-analytics/{tree_id}",
    context_path = "/api/v1/classrooms",
    responses(
        (status = 200, description = "Successfully retrieved learning analytics.", content_type = "application/zip"),
        (status = 400, description = "Classroom with given id cannot be found, or no tree with given id can be found in classroom."),
        (status = 401, description = ApiError::MissingAuthentication.to_string()),
        (status = 403, description = ApiError::NoPermission.to_string()),
        (status = 500, description = "Internal server error."),
    ),
    params(
        ("session" = Session, Cookie),
        ("classroom_id" = i32, Path),
        ("tree_id" = i32, Path),
    )
)]
/// Retrieve a raw export of the learning analytics of a tree in a classroom.
///
/// # Arguments
/// `session` - The session cookie of the user.
///
/// `classroom_id` - The classroom to retrieve data from.
///
/// `tree_id` - The id in the classroom to retrieve.
///
/// # Returns
/// A zip containing:
/// - `tree_sessions.csv` - General tree usage information per student.
/// - `card_usages.csv` - Card-specific usage information per student/card-combination.
/// - `cards.csv` - Information on content and position of each card in the tree.
/// - `tree.csv` - Information of the tree.
/// - `metadata.json` - Information on the scope, contents and semantics of the export.
///
/// # Errors
/// Returns [`MissingTree`](ApiError::MissingTree) if the tree does not exist in the classroom.
///
/// Returns [`MissingClassroom`](ApiError::MissingClassroom) if the classroom does not exist.
///
/// Returns [`NoPermission`](ApiError::NoPermission) if the user does not have the permission to
/// retrieve this data from the classroom.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException), [`ResponseBuilderException`](ApiError::ResponseBuilderException),
/// [`TempfileReadException`](ApiError::TempfileReadException), [`TempfileWriteException`](ApiError::TempfileWriteException),
/// or [`ZipException`](ApiError::ZipException) instead.
pub(super) async fn retrieve_learning_analytics(
    session: Session,
    Extension(db): Extension<PgPool>,
    Path((classroom_id, tree_id)): Path<(i32, i32)>,
) -> Result<Response<Body>, ApiError> {
    // Start a consistent and read-only database transaction.
    let mut tx = db.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;

    // Check if the user has permissions to moderate the classroom and to view the tree.
    verify_classroom_permissions(&mut *tx, classroom_id, &session).await?;
    if !check_tree_in_classroom(&mut *tx, &classroom_id, &tree_id).await? {
        return Err(ApiError::MissingTree(tree_id));
    }
    verify_tree_accessible_by_user(&mut tx, tree_id, Some(&session)).await?;

    // Generate the CSV files.
    let tree_sessions_csv =
        retrieve_classroom_usage_sessions_by_tree(&mut tx, classroom_id, &tree_id).await?;
    let card_usages_csv =
        retrieve_classroom_card_usage_by_tree(&mut tx, classroom_id, &tree_id).await?;
    let cards_csv = retrieve_full_card_data_of_tree(&mut tx, tree_id).await?;
    let tree_csv = retrieve_all_tree_data(&mut tx, &tree_id).await?;

    tx.commit().await?;

    // Construct a metadata file.
    let metadata = get_classroom_export_metadata(classroom_id, tree_id);

    let metadata_file = NamedTempFile::new().map_err(|_| ApiError::TempfileWriteException)?;

    let mut writer = BufWriter::new(metadata_file);

    serde_json::to_writer_pretty(&mut writer, &metadata)
        .map_err(|_| ApiError::TempfileWriteException)?;

    writer
        .flush()
        .map_err(|_| ApiError::TempfileWriteException)?;

    let metadata_file = writer
        .into_inner()
        .map_err(|_| ApiError::TempfileWriteException)?;

    // Create the ZIP archive.
    let mut zip_tempfile = NamedTempFile::new().map_err(|_| ApiError::TempfileWriteException)?;

    {
        let mut zip = ZipWriter::new(zip_tempfile.as_file_mut());

        add_tempfile_to_zip(&mut zip, "tree_sessions.csv", &tree_sessions_csv)?;
        add_tempfile_to_zip(&mut zip, "card_usages.csv", &card_usages_csv)?;
        add_tempfile_to_zip(&mut zip, "cards.csv", &cards_csv)?;
        add_tempfile_to_zip(&mut zip, "tree.csv", &tree_csv)?;
        add_tempfile_to_zip(&mut zip, "metadata.json", &metadata_file)?;

        zip.finish()?;
    }

    // Convert the ZIP temporary file into a Tokio-compatible file.
    let mut std_file = zip_tempfile.into_file();
    std_file
        .seek(SeekFrom::Start(0))
        .map_err(|_| ApiError::TempfileReadException)?;
    let file = TokioFile::from_std(std_file);

    // Stream the ZIP to the client.
    let body = Body::from_stream(ReaderStream::new(file));

    let filename = format!("learning_analytics_classroom_{classroom_id}_tree_{tree_id}.zip");

    let content_disposition = format!("attachment; filename=\"{filename}\"");

    let response = Response::builder()
        .header(header::CONTENT_TYPE, "application/zip")
        .header(header::CONTENT_DISPOSITION, content_disposition)
        .body(body)
        .map_err(|_| ApiError::ResponseBuilderException)?;

    Ok(response)
}

/// Get an [`ExportMetadata`], containing the metadata for the classroom learning analytics export
/// for a single tree.
fn get_classroom_export_metadata(classroom_id: i32, tree_id: i32) -> ExportMetadata {
    let mut metadata = ExportMetadata::new(classroom_id, tree_id);

    metadata
        .add_file(
            "tree_sessions.csv",
            FileMetadata::new(
                "Tree usage information for students in the classroom.",
                "One row per eligible student.",
            )
                .add_column("student_id", "integer", "Pseudonymous identifier of the student within the classroom.")
                .add_column("times_opened", "integer", "Total number of recorded times the student opened the tree. 0 if student never opened the tree.")
                .add_column("first_opened_at", "timestamp", "Timestamp of the student's first recorded opening of the tree. Null if student never opened the tree.")
                .clone(),
        )
        .add_file(
            "card_usages.csv",
            FileMetadata::new(
                "Card usage information for students and cards belonging to the exported tree.",
                "One row per student/card combination.",
            )
                .add_column("student_id", "integer", "Pseudonymous identifier of the student within the classroom.")
                .add_column("card_id", "integer", "Unique identifier of the card.")
                .add_column("seconds_elapsed", "number", "Elapsed seconds between the student's first tree opening and first card opening.")
                .clone()
        )
        .add_file(
            "cards.csv",
            FileMetadata::new(
                "Card information and their positions within the tree.",
                "One row per card in the tree.",
            )
                .add_column("card_id", "integer", "Unique identifier of the card.")
                .add_column("tree_id", "integer", "Unique identifier of tree containing the card.")
                .add_column("position", "string", "Hierarchical position of the card within the tree. For example, 3.1 identifies the first card of the third root branch, and 3.1.2 the second child of that card.")
                .add_column("front", "string", "Text displayed on before the card is opened.")
                .add_column("back", "string", "Text displayed once the card is opened.")
                .clone()
        )
        .add_file(
            "tree.csv",
            FileMetadata::new(
                "Tree information.",
                "One row.",
            )
                .add_column("tree_id", "integer", "Unique identifier of the tree.")
                .add_column("title", "string", "Title of the tree.")
                .add_column("description", "string", "Short description of the tree.")
                .add_column("assignment", "string", "Full assignment text.")
                .add_column("language", "string", "Name of the language of the tree.")
                .add_column("subject", "string", "Name of the (school) subject the tree is related to. May be null if no subject is attached to the tree.")
                .add_column("book_isbn", "integer", "ISBN of the book the tree is related to. May be null if no book is attached to the tree.")
                .add_column("created_at", "timestamp", "Timestamp of when the tree was first created.")
                .add_column("last_modified", "timestamp", "Timestamp of when the tree was last modified.")
                .clone()
        );

    metadata
}

/// Helper function that adds a [`NamedTempFile`] to a [`ZipWriter`].
///
/// # Arguments
/// `zip` - The [`&mut ZipWriter`] to modify.
///
/// `filename` - The name of the file within the zip.
///
/// `tempfile` - The [`NamedTempFile`] to add.
///
/// # Returns
/// Nothing.
///
/// # Errors
/// May return a [`TempfileReadException`](ApiError::TempfileReadException) or [`ZipException`](ApiError::ZipException) instead.
fn add_tempfile_to_zip<W: Write + Seek>(
    zip: &mut ZipWriter<W>,
    filename: &str,
    tempfile: &NamedTempFile,
) -> Result<(), ApiError> {
    zip.start_file(filename, SimpleFileOptions::default())?;
    let mut source = tempfile
        .reopen()
        .map_err(|_| ApiError::TempfileReadException)?;
    source
        .seek(SeekFrom::Start(0))
        .map_err(|_| ApiError::TempfileReadException)?;
    io::copy(&mut source, &mut *zip).map_err(|_| ApiError::ZipException)?;

    Ok(())
}

/// Checks whether the classroom exists and if it is owned by the user, or if the user is an admin.
/// As of now this function does not take into account eventual collaborators as this is currently not implemented for classrooms,
/// this function would need to be updated if this were the case in the future.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `classroom_id` - The id of the classroom whose ownership needs to be verified.
///
/// `session` - The session cookie of the user, used to verify ownership.
///
/// # Returns
/// Nothing.
///
/// # Errors
/// Returns [`NoPermission`](ApiError::NoPermission) if the user does not have permission to modify the classroom for the given `classroom_id`.
///
/// Returns [`MissingClassroom`](ApiError::MissingClassroom) if there is no classroom with `classroom_id`.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn verify_classroom_permissions(
    db: impl PgExecutor<'_>,
    classroom_id: i32,
    session: &Session,
) -> Result<(), ApiError> {
    let owner_id = get_classroom_owner_from_id(db, classroom_id).await?;

    if session.account_type == AccountType::Admin || session.user_id == owner_id {
        Ok(())
    } else {
        Err(ApiError::NoPermission)
    }
}
