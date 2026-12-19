/*
    This program has been developed by students from the bachelor Computer Science at
    Utrecht University within the Software Project course.
    © Copyright Utrecht University (Department of Information and Computing Sciences)
*/

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use std::fmt::Display;

/// The Error type to be returned by our application. Converts to various HTTP status codes and
/// error messages to be displayed on a frontend.
#[derive(Debug, PartialEq, Eq)]
pub enum ApiError {
    //------------------//
    // 400: BAD REQUEST //
    //------------------//
    /// An error to be returned when `lettre` fails to parse an e-mail.
    EmailParseError,
    /// An error to return when a name contains characters outside the accepted standard.
    IllegalName,
    /// An error to return when a password does not contain the appropriate characters.
    IllegalPassword,
    /// An error to return when a tag contains characters which fall outside the accepted standard.
    IllegalTag,
    /// An error to return when an input provided is too long for the database.
    InputLengthExceeded(&'static str, usize),
    /// An error to return when an input provided is too short to be valid.
    InputLengthNotMet(&'static str, usize),
    /// An error to return when a user tries to authorize themselves as a co-author on their own tree.
    InvalidAuthorisationTarget,
    /// An error to return when an invalid image type is attempted to be put in the database.
    InvalidImageType,
    /// An error to return when an invalid isbn is attempted to be put in the database.
    InvalidIsbn,
    /// An error to return when the user requests a page that doesn't exist.
    InvalidPage,
    /// An error to return when the user attempts to add a language that already exists.
    LanguageExists(String),
    /// An error to return when the user requests a page number that exceeds the defined maximum.
    MaxPageNumberExceeded(i32),
    /// An error to return when the user requests a page size that exceeds the defined maximum.
    MaxPageSizeExceeded(i32),
    /// An error to return when the new tree structure doesn't match the list of cards matched
    /// to the tree in the cards table.
    MismatchedStructure,
    /// An error to return when a card is attempted to be updated, which does not yet exist.
    MissingCard(i32),
    /// An error to return when a non-existing `classroom_id` is used to access a classroom.
    MissingClassroom(i32),
    /// An error to return when a non-existing `language` is used when creating or updating a tree.
    MissingLanguage(String),
    /// An error to return when a non-existing `lesson_id` is used to access a lesson.
    MissingLesson(i32),
    /// An error to return when a non-existing `subject_id` is used when creating or updating a tree.
    MissingSubject(i32),
    /// An error to return when a non-existing `tree_id` is used to access a tree.
    MissingTree(i32),
    /// An error to return when a non-existing `user_id` is used to access a user.
    MissingUser(i32),
    /// An error to return when a non-existing `username` is used to access a user.
    MissingUsername(String),
    /// An error to return when `add_new_image` has been called with an empty body.
    NoImageBodyProvidedException,
    /// An error to return when a tree is added with a default structure containing cards.
    NonEmptyStructure,
    /// An error to return when the user attempts to add a subject that already exists.
    SubjectExists(String),
    /// An error to return when the classroom id could not be retrieved from the api uri.
    ClassroomIdRetrievalError,

    //-------------------//
    // 401: UNAUTHORIZED //
    //-------------------//
    /// An error to be returned by `Axum` when a user provides a session that cannot be retrieved
    /// from the database. It may have expired.
    InvalidSession,
    /// An error to be returned by `Axum` when a protected endpoint is accessed without providing
    /// a session.
    MissingAuthentication,

    //----------------//
    // 403: FORBIDDEN //
    //----------------//
    /// An error to return when a user tries to do something for which they are not properly
    /// authorized.
    NoPermission,

    //------------------------//
    // 429: TOO MANY REQUESTS //
    //------------------------//
    /// An error to return when a user exceeds the ratelimit.
    RateLimitExceeded,

    //----------------------------//
    // 500: INTERNAL SERVER ERROR //
    //----------------------------//
    /// An error to be returned by `create_dir_all` when it is unable to find or create a directory.
    CreateDirException,
    /// A generic exception to return when the database fails on something unexpected.
    /// Do not use this in place of proper error handling.
    DatabaseException,
    /// An error to return when a request is denied because a limit on the database memory
    /// disallows it.
    DatabaseMemoryCap,
    /// An error to be returned by `File::create` or `File::write_all` when it is unable to create or write to a file.
    FileWriteException,
    /// An error to return when hashing fails (on creating or verifying a hash).
    HashException,
    /// An error to return when invalid data is found in the database.
    InvalidDataFound,
    /// An error to be returned by `add_image` if adding the image to the database fails.
    ImageAddFail,
    /// An exception to return when lettre fails on something unexpected.
    LettreException,
    /// An exception to return when an exception occurs while building an `axum` response.
    ResponseBuilderException,
    /// An exception to return when serde fails on something unexpected.
    SerdeException,
    /// An exception to be returned when lettre fails to send an e-mail.
    SmtpError,
    /// An error to be returned when an error occurs while reading a temporary file.
    TempfileReadException,
    /// An error to be returned when an error occurs while writing a temporary file.
    TempfileWriteException,
    /// An error to be returned by `jsonwebtoken` if the encoding of a token fails.
    TokenCreationException,
    /// An error to be returned when an exception occurs during the creation or manipulation of a zip file.
    ZipException,
}

impl From<sqlx::Error> for ApiError {
    /// Convert `SQLx` errors to our own [`ApiError`], so that ? can be used on `SQLx` results.
    fn from(error: sqlx::Error) -> Self {
        tracing::error!("sqlx error: {}", error);
        ApiError::DatabaseException
    }
}

impl From<serde_json::Error> for ApiError {
    /// Convert `serde` errors to our own [`ApiError`], so that ? can be used on `serde` results.
    fn from(error: serde_json::Error) -> Self {
        tracing::error!("serde error: {}", error);
        ApiError::SerdeException
    }
}

impl From<lettre::address::AddressError> for ApiError {
    /// Convert `lettre` address errors to our own [`ApiError`], so that ? can be used on `lettre` address results.
    fn from(error: lettre::address::AddressError) -> Self {
        tracing::error!("lettre address error: {}", error);
        ApiError::EmailParseError
    }
}

impl From<lettre::transport::smtp::Error> for ApiError {
    /// Convert `lettre` smtp errors to our own [`ApiError`], so that ? can be used on `lettre` smtp results.
    fn from(error: lettre::transport::smtp::Error) -> Self {
        tracing::error!("lettre smtp error: {}", error);
        ApiError::SmtpError
    }
}

impl From<lettre::error::Error> for ApiError {
    /// Convert `lettre`'s generic errors to our own [`ApiError`], so that ? can be used on generic `lettre` results.
    fn from(error: lettre::error::Error) -> Self {
        tracing::error!("lettre generic error: {}", error);
        ApiError::LettreException
    }
}

impl From<tempfile::PersistError> for ApiError {
    fn from(error: tempfile::PersistError) -> Self {
        tracing::error!("tempfile error: {}", error);
        ApiError::TempfileWriteException
    }
}

impl From<zip::result::ZipError> for ApiError {
    fn from(error: zip::result::ZipError) -> Self {
        tracing::error!("zip error: {}", error);
        ApiError::ZipException
    }
}

// Define how errors should be converted to messages.
#[allow(clippy::too_many_lines)]
impl Display for ApiError {
    #[allow(clippy::too_many_lines)]
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self {
            //------------------//
            // 400: BAD REQUEST //
            //------------------//
            ApiError::EmailParseError => write!(f, "Could not parse email."),
            ApiError::IllegalName => write!(f, "Name contains illegal characters."),
            ApiError::IllegalPassword => write!(f, "Password does not meet all requirements."),
            ApiError::IllegalTag => write!(f, "Tag contains illegal characters."),
            ApiError::InputLengthExceeded(offending_string, max_length) => {
                write!(
                    f,
                    "Input in field \"{offending_string}\" exceeds the maximum length of {max_length} characters."
                )
            }
            ApiError::InputLengthNotMet(offending_string, min_length) => {
                write!(
                    f,
                    "Input in field \"{offending_string}\" does not meet the minimum length of {min_length} characters."
                )
            }
            ApiError::InvalidAuthorisationTarget => {
                write!(f, "Cannot authorize this target.")
            }
            ApiError::InvalidImageType => {
                write!(f, "An invalid image type was uploaded.")
            }
            ApiError::InvalidIsbn => {
                write!(f, "An invalid isbn was uploaded.")
            }
            ApiError::InvalidPage => {
                write!(f, "This page does not exist.")
            }
            ApiError::LanguageExists(language) => {
                write!(f, "Language \"{language}\" already exists.")
            }
            ApiError::MaxPageNumberExceeded(max_page) => {
                write!(f, "You may not request a page higher than {max_page}.")
            }
            ApiError::MaxPageSizeExceeded(max_size) => {
                write!(
                    f,
                    "You may not request more than {max_size} items per page."
                )
            }
            ApiError::MismatchedStructure => write!(
                f,
                "The provided structure does not match the cards found in the database. Make sure to update the database with any new or removed cards first."
            ),
            ApiError::MissingCard(id) => write!(f, "The card with id {id} could not be found."),
            ApiError::MissingClassroom(id) => {
                write!(f, "The classroom with id {id} could not be found.")
            }
            ApiError::MissingLanguage(lang) => write!(f, "The language {lang} does not exist."),
            ApiError::MissingLesson(id) => {
                write!(f, "The lesson with id {id} could not be found.")
            }
            ApiError::MissingSubject(id) => write!(f, "The subject with id {id} does not exist."),
            ApiError::MissingTree(id) => write!(f, "The tree with id {id} could not be found."),
            ApiError::MissingUser(id) => write!(f, "The user with id {id} could not be found."),
            ApiError::MissingUsername(username) => {
                write!(f, "The user with username {username} could not be found.")
            }
            ApiError::NoImageBodyProvidedException => {
                write!(f, "No image body has been provided.")
            }
            ApiError::NonEmptyStructure => write!(
                f,
                "The tree structure contains cards, make sure to initialize a tree without cards."
            ),
            ApiError::SubjectExists(subject) => {
                write!(f, "Subject \"{subject}\" already exists.")
            }
            ApiError::ClassroomIdRetrievalError => write!(
                f,
                "The classroom id could not be retrieved from the API uri"
            ),

            //-------------------//
            // 401: UNAUTHORIZED //
            //-------------------//
            ApiError::InvalidSession => {
                write!(f, "Invalid authorisation. Your session may have expired.")
            }
            ApiError::MissingAuthentication => write!(f, "You need to be logged in to do this."),

            //----------------//
            // 403: FORBIDDEN //
            //----------------//
            ApiError::NoPermission => write!(f, "You are not authorised to do this."),

            //------------------------//
            // 429: TOO MANY REQUESTS //
            //------------------------//
            ApiError::RateLimitExceeded => write!(f, "You are sending too many requests."),

            //----------------------------//
            // 500: INTERNAL SERVER ERROR //
            //----------------------------//
            ApiError::CreateDirException => {
                write!(f, "An unexpected directory creation error occurred.")
            }
            ApiError::DatabaseException => write!(f, "An unexpected database error occurred."),
            ApiError::DatabaseMemoryCap => write!(
                f,
                "Request was denied, because a database memory cap was exceeded."
            ),
            ApiError::FileWriteException => {
                write!(
                    f,
                    "An unexpected error occurred while writing a file. Check if you have write permisions, the path is valid and whether the disk has space."
                )
            }
            ApiError::HashException => write!(f, "An unexpected hash error occurred."),
            ApiError::ImageAddFail => {
                write!(
                    f,
                    "Something went wrong while adding the image to the database"
                )
            }
            ApiError::InvalidDataFound => write!(f, "Data was found corrupted."),
            ApiError::LettreException => {
                write!(
                    f,
                    "An unexpected error occurred while constructing an e-mail."
                )
            }
            ApiError::ResponseBuilderException => {
                write!(
                    f,
                    "An unexpected error occurred during the http response creation."
                )
            }
            ApiError::SerdeException => {
                write!(f, "An unexpected (de)serialization error occurred.")
            }
            ApiError::SmtpError => {
                write!(f, "An unexpected error occurred while sending an e-mail.")
            }
            ApiError::TempfileReadException => {
                write!(
                    f,
                    "An unexpected error occurred while reading a temporary file."
                )
            }
            ApiError::TempfileWriteException => {
                write!(
                    f,
                    "An unexpected error occurred while writing a temporary file."
                )
            }
            ApiError::TokenCreationException => {
                write!(f, "An unexpected session creation error occurred.")
            }
            ApiError::ZipException => {
                write!(f, "An unexpected zip error occurred.")
            }
        }
    }
}

impl ApiError {
    /// Convert our [`ApiError`] into a [`StatusCode`] usable by `Axum`.
    fn to_status_code(&self) -> StatusCode {
        match &self {
            ApiError::EmailParseError
            | ApiError::IllegalName
            | ApiError::IllegalPassword
            | ApiError::IllegalTag
            | ApiError::InputLengthExceeded(_, _)
            | ApiError::InputLengthNotMet(_, _)
            | ApiError::InvalidAuthorisationTarget
            | ApiError::InvalidImageType
            | ApiError::InvalidIsbn
            | ApiError::InvalidPage
            | ApiError::LanguageExists(_)
            | ApiError::MaxPageNumberExceeded(_)
            | ApiError::MaxPageSizeExceeded(_)
            | ApiError::MismatchedStructure
            | ApiError::MissingCard(_)
            | ApiError::MissingClassroom(_)
            | ApiError::MissingLanguage(_)
            | ApiError::MissingLesson(_)
            | ApiError::MissingSubject(_)
            | ApiError::MissingTree(_)
            | ApiError::MissingUser(_)
            | ApiError::MissingUsername(_)
            | ApiError::NoImageBodyProvidedException
            | ApiError::NonEmptyStructure
            | ApiError::SubjectExists(_)
            | ApiError::ClassroomIdRetrievalError => StatusCode::BAD_REQUEST,

            ApiError::InvalidSession | ApiError::MissingAuthentication => StatusCode::UNAUTHORIZED,

            ApiError::NoPermission => StatusCode::FORBIDDEN,

            ApiError::RateLimitExceeded => StatusCode::TOO_MANY_REQUESTS,

            ApiError::CreateDirException
            | ApiError::DatabaseException
            | ApiError::DatabaseMemoryCap
            | ApiError::FileWriteException
            | ApiError::HashException
            | ApiError::ImageAddFail
            | ApiError::InvalidDataFound
            | ApiError::LettreException
            | ApiError::SerdeException
            | ApiError::SmtpError
            | ApiError::ResponseBuilderException
            | ApiError::TempfileReadException
            | ApiError::TempfileWriteException
            | ApiError::TokenCreationException
            | ApiError::ZipException => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl IntoResponse for ApiError {
    /// Convert our [`ApiError`] into an `Axum` [`Response`].
    fn into_response(self) -> Response {
        let message = self.to_string();
        let status = self.to_status_code();
        (status, message).into_response()
    }
}
