/*
    This program has been developed by students from the bachelor Computer Science at
    Utrecht University within the Software Project course.
    © Copyright Utrecht University (Department of Information and Computing Sciences)
*/
use crate::db::trees::get_queried_list;
use crate::errors::ApiError;
use crate::structs::classrooms::{
    ClassroomAddData, ClassroomMetaData, LessonAddData, LessonMetaData, LessonWithTrees,
};
use crate::structs::pagination::PaginationOptions;
use crate::structs::session::{ClassroomSession, Session};
use crate::structs::trees::TreeFilters;
use chrono::{DateTime, Utc};
use futures_util::TryStreamExt;
use rand::prelude::*;
use sqlx::{Connection, PgConnection, PgExecutor, query, query_scalar};
use std::io::Write;
use tempfile::NamedTempFile;

/// In a loop, generates a random join code consisting of 6 characters and checks if it already exists.
///
/// # Arguments
/// `db` - A [`&mut PgConnection`](PgConnection) to the Postgres database.
///
/// # Returns
/// A unique join code.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException).
pub async fn generate_random_code(db: &mut PgConnection) -> Result<String, ApiError> {
    let allowed_characters: Vec<char> = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".chars().collect();

    let mut number: String;

    loop {
        number = {
            let mut rng = rand::rng();
            (0..6)
                .map(|_| allowed_characters.choose(&mut rng).unwrap())
                .collect::<String>()
        };

        let exists = query!(
            "SELECT EXISTS(SELECT * FROM classrooms WHERE join_code = $1)",
            number
        )
        .fetch_one(&mut *db)
        .await?
        .exists
        .unwrap();

        if !exists {
            return Ok(number);
        }
    }
}

/// Adds a classroom to the database.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](PgConnection).
///
/// `classroom_add_data` - The basic data for the classroom filled in by the user.
///
/// `owner_id` - The id of the user that creates the classroom and will be its owner.
///
/// `join_code` - The unique code that students can join the classroom with.
///
/// # Returns
/// The id of the classroom.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException).
pub async fn add_classroom(
    db: impl PgExecutor<'_>,
    classroom_add_data: &ClassroomAddData,
    owner_id: i32,
    join_code: &str,
) -> Result<i32, ApiError> {
    Ok(query!(
        "INSERT INTO classrooms (owner_id, name, description, join_code) VALUES ($1, $2, $3, $4) RETURNING id",
        owner_id,
        classroom_add_data.name,
        classroom_add_data.description,
        join_code
    )
    .fetch_one(db)
    .await?
    .id)
}

/// Validates the join code for a classroom.
/// Also checks if the classroom is joinable.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](PgConnection).
///
/// `join_code` - The unique join code for the classroom.
///
/// # Returns
/// The id of the classroom if the join code is correct and the classroom is joinable.
///
/// # Errors
/// If the join code is not correct or the classroom is not joinable, returns [`None`].
///
/// May return a [`DatabaseException`](ApiError::DatabaseException).
pub async fn validate_join_code(
    db: impl PgExecutor<'_>,
    join_code: &str,
) -> Result<Option<i32>, ApiError> {
    let classroom = query!(
        "SELECT id, joinable FROM classrooms WHERE join_code = $1",
        join_code
    )
    .fetch_optional(db)
    .await?;

    let Some(classroom) = classroom else {
        return Ok(None);
    };

    if !classroom.joinable {
        return Ok(None);
    }

    Ok(Some(classroom.id))
}

/// Adds a new user to the `classroom_users` database table for some classroom.
/// Uses a transaction to ensure no two users get the same assigned number.
///
/// # Arguments
/// `db` - A [`&mut PgConnection`](PgConnection) to the Postgres database.
///
/// `classroom_id` - The id of the classroom.
///
/// `name` - The name of the new user. Doesn't have to be unique.
///
/// # Returns
/// The unique number assigned to the user.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException).
pub async fn add_new_user_to_classroom(
    db: &mut PgConnection,
    classroom_id: i32,
    name: &str,
) -> Result<i32, ApiError> {
    let mut transaction = (*db).begin().await?;

    let num = query!(
        "SELECT student_id_increment FROM classrooms WHERE id = $1 FOR NO KEY UPDATE",
        classroom_id
    )
    .fetch_one(&mut *transaction)
    .await?
    .student_id_increment;

    query!(
        "UPDATE classrooms SET student_id_increment = $1 WHERE id = $2",
        num + 1,
        classroom_id
    )
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;

    query!(
        "INSERT INTO classroom_users (classroom_id, name, id_within_classroom) VALUES ($1, $2, $3)",
        classroom_id,
        name,
        num
    )
    .execute(&mut *db)
    .await?;

    Ok(num)
}

/// Retrieves the name connected to a user number in a classroom.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](PgConnection).
///
/// `classroom_id` - The id of the classroom.
///
/// `user_id` - The user number. Is unique within a classroom.
///
/// # Returns
/// The name assigned to the user in a [`Option`] wrapper.
/// If the user number doesn't exist, returns `None`.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException).
pub async fn get_name_by_number(
    db: impl PgExecutor<'_>,
    classroom_id: i32,
    user_id: i32,
) -> Result<Option<String>, ApiError> {
    Ok(query_scalar!(
        "SELECT name FROM classroom_users WHERE classroom_id = $1 AND id_within_classroom = $2",
        classroom_id,
        user_id
    )
    .fetch_optional(db)
    .await?)
}

/// Get the list of all classrooms at a given page from an owner id.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `page` - Which page is requested.
///
/// `id` - The id of the user for whom we need to return the amount of classrooms.
///
/// # Returns
/// A list with the classrooms at the requested page.
///
/// # Errors
/// Returns [`InvalidPage`](ApiError::InvalidPage) if the requested page is empty.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_all_classrooms_from_owner_id(
    db: impl PgExecutor<'_>,
    id: i32,
    page: &PaginationOptions,
) -> Result<Vec<ClassroomMetaData>, ApiError> {
    let limit = i64::from(page.get_size());
    let offset = i64::from((page.get_page() - 1) * page.get_size());

    let classrooms = query!(
        "SELECT name, description, id, created_at, owner_id FROM classrooms
         WHERE owner_id = $3
         LIMIT $1 OFFSET $2",
        limit,
        offset,
        id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| ClassroomMetaData {
        id: r.id,
        name: r.name,
        description: r.description,
        created_at: r.created_at,
        owner_id: r.owner_id,
    })
    .collect::<Vec<ClassroomMetaData>>();

    Ok(classrooms)
}

/// Gets the number of classrooms a user owns from an owner id.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `id` - The id of the user for whom we need to return the number of classrooms.
///
/// # Returns
/// The number of classrooms a user owns.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_classroom_count_from_owner_id(
    db: impl PgExecutor<'_>,
    id: i32,
) -> Result<i64, ApiError> {
    let classroom_count: i64 =
        query_scalar!("SELECT COUNT(*) FROM classrooms WHERE owner_id = $1", id)
            .fetch_one(db)
            .await?
            .ok_or(ApiError::DatabaseException)?;

    Ok(classroom_count)
}

/// Get the list of all classrooms at a given page from a set of classroom ids.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `page` - Which page is requested.
///
/// `ids` - The id of the user for whom we need to return the amount of classrooms.
///
/// # Returns
/// A list with the classrooms at the requested page.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_all_classrooms_from_ids(
    db: impl PgExecutor<'_>,
    ids: &Vec<i32>,
    page: &PaginationOptions,
) -> Result<Vec<ClassroomMetaData>, ApiError> {
    let limit = i64::from(page.get_size());
    let offset = i64::from((page.get_page() - 1) * page.get_size());

    let classrooms = query!(
        "SELECT name, description, id, created_at, owner_id FROM classrooms
         WHERE id = ANY($3)
         LIMIT $1 OFFSET $2",
        limit,
        offset,
        ids,
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|r| ClassroomMetaData {
        id: r.id,
        name: r.name,
        description: r.description,
        created_at: r.created_at,
        owner_id: r.owner_id,
    })
    .collect::<Vec<ClassroomMetaData>>();

    Ok(classrooms)
}

/// Gets the number of classrooms from a set of ids.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `id` - The id of the user for whom we need to return the number of classrooms.
///
/// # Returns
/// The number of classrooms a user owns.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_classroom_count_from_ids(
    db: impl PgExecutor<'_>,
    ids: &Vec<i32>,
) -> Result<i64, ApiError> {
    let classroom_count: i64 =
        query_scalar!("SELECT COUNT(*) FROM classrooms WHERE id = ANY($1)", ids)
            .fetch_one(db)
            .await?
            .ok_or(ApiError::DatabaseException)?;

    Ok(classroom_count)
}

/// Get the metadata of a classroom from the classroom id.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `classroom_id` - The id of the classroom of which the metadata is queried.
///
/// # Returns
/// The metadata of the classroom as a [`ClassroomMetaData`].
///
/// # Errors
/// Returns [`MissingClassroom`](ApiError::MissingClassroom) if the classroom doesn't exist.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_classroom_metadata_from_id(
    db: impl PgExecutor<'_>,
    classroom_id: i32,
) -> Result<ClassroomMetaData, ApiError> {
    let classroom = query!(
        "SELECT name, description, id, created_at, owner_id FROM classrooms WHERE id = $1",
        classroom_id,
    )
    .fetch_optional(db)
    .await?;

    let Some(classroom) = classroom else {
        return Err(ApiError::MissingClassroom(classroom_id));
    };

    Ok(ClassroomMetaData {
        id: classroom.id,
        name: classroom.name,
        description: classroom.description,
        owner_id: classroom.owner_id,
        created_at: classroom.created_at,
    })
}

/// Get the id of the owner of a classroom.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `classroom_id` - The id of the classroom of which the owner is queried.
///
/// # Returns
/// The id of the owner of the classroom as a `i32`.
///
/// # Errors
/// Returns [`MissingClassroom`](ApiError::MissingClassroom) if the classroom doesn't exist.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_classroom_owner_from_id(
    db: impl PgExecutor<'_>,
    classroom_id: i32,
) -> Result<i32, ApiError> {
    let owner = query!(
        "SELECT owner_id FROM classrooms WHERE id = $1",
        classroom_id,
    )
    .fetch_optional(db)
    .await?;

    let Some(owner) = owner else {
        return Err(ApiError::MissingClassroom(classroom_id));
    };

    Ok(owner.owner_id)
}

/// Get the join code of a classroom.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `classroom_id` - The id of the classroom of which the owner is queried.
///
/// # Returns
/// The join code of the classroom as a `String`.
///
/// # Errors
/// Returns [`MissingClassroom`](ApiError::MissingClassroom) if the classroom doesn't exist.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_classroom_join_code_from_id(
    db: impl PgExecutor<'_>,
    classroom_id: i32,
) -> Result<String, ApiError> {
    let join_code = query!(
        "SELECT join_code FROM classrooms WHERE id = $1",
        classroom_id,
    )
    .fetch_optional(db)
    .await?;

    let Some(join_code) = join_code else {
        return Err(ApiError::MissingClassroom(classroom_id));
    };

    Ok(join_code.join_code)
}

/// Adds a lesson to the database.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](PgConnection).
///
/// `lesson_add_data` - The data for the lesson in the form of [`LessonAddData`].
///
/// `classroom_id` - The id of the classroom to which the lesson will belong.
///
/// # Returns
/// The id of the lesson.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException).
#[allow(clippy::cast_possible_truncation)]
pub async fn add_lesson(
    db: &mut PgConnection,
    lesson_add_data: &LessonAddData,
    classroom_id: i32,
) -> Result<i32, ApiError> {
    let mut transaction = db.begin().await?;
    let order_number: i32 = query_scalar!(
        "SELECT COUNT(*) FROM lessons WHERE classroom_id=$1",
        classroom_id,
    )
    .fetch_one(&mut *transaction)
    .await?
    .unwrap_or(0) as i32;
    let id: i32 = query!(
        "INSERT INTO lessons (classroom_id, order_number, name, description, published) VALUES ($1, $2, $3, $4, $5) RETURNING id",
        classroom_id,
        (order_number + 1),
        lesson_add_data.name,
        lesson_add_data.description,
        lesson_add_data.published,
    ).fetch_one(&mut *transaction).await?.id;
    transaction.commit().await?;

    Ok(id)
}

/// Get the classroom to which a lesson belongs.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `lesson_id` - The id of the lesson of which the corresponding classroom is queried.
///
/// # Returns
/// The id of the classroom as a [`Some`] if the lesson exists, or a [`None`] if it doesn't.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_classroom_from_lesson(
    db: impl PgExecutor<'_>,
    lesson_id: i32,
) -> Result<Option<i32>, ApiError> {
    let classroom_id = query!("SELECT classroom_id FROM lessons WHERE id = $1", lesson_id)
        .fetch_optional(db)
        .await?
        .map(|r| r.classroom_id);

    Ok(classroom_id)
}

/// Adds an existing tree to a lesson in the database.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](PgConnection).
///
/// `lesson_id` - The id of the lesson to which the tree will belong.
///
/// `tree_id` - The id of the tree which should be added to the lesson.
///
/// # Returns
/// Nothing.
///
/// # Errors
/// Returns a [`MissingTree`](ApiError::MissingTree) if the tree with the given id does not exist.
///
/// May return a [`DatabaseException`](ApiError::DatabaseException).
pub async fn add_existing_tree_to_lesson(
    db: &mut PgConnection,
    lesson_id: i32,
    tree_id: i32,
) -> Result<(), ApiError> {
    let mut transaction = db.begin().await?;

    let tree_exists = query!("SELECT EXISTS(SELECT 1 FROM trees WHERE id=$1)", tree_id)
        .fetch_one(&mut *transaction)
        .await?
        .exists
        .ok_or(ApiError::DatabaseException)
        .unwrap();

    if !tree_exists {
        return Err(ApiError::MissingTree(tree_id));
    }

    let is_duplicate = query!(
        "SELECT * FROM lesson_trees WHERE (lesson_id=$1 AND tree_id=$2)",
        lesson_id,
        tree_id,
    )
    .fetch_optional(&mut *transaction)
    .await?;

    if is_duplicate.is_some() {
        return Ok(());
    }

    query!(
        "INSERT INTO lesson_trees (lesson_id, tree_id) VALUES ($1, $2)",
        lesson_id,
        tree_id,
    )
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;

    Ok(())
}

/// Retrieves the lessons combined with the tree ids in the lessons from a classroom id.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](sqlx::PgConnection).
///
/// `classroom_id` - The classroom id to get the data for.
///
/// `session` - An option to indicate whether unpublished lessons should be included
/// (for teachers, add [`Some(Session)`](Session); for students, add [`None`]).
///
/// # Returns
/// Returns a [`Vec<LessonWithTrees>`](LessonWithTrees) that contains the lesson metadata and the
/// trees information.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_lessons_with_tree_ids_from_classroom(
    db: &mut PgConnection,
    classroom_id: i32,
    session: Option<&Session>,
) -> Result<Vec<LessonWithTrees>, ApiError> {
    let all_lesson_metadata = query!(
        "SELECT id, name, order_number, description, published, created_at
         FROM lessons
         WHERE classroom_id = $1",
        classroom_id,
    )
    .fetch_all(&mut *db)
    .await?;

    let page = PaginationOptions::new(1, 100, 1, 100)?;

    let mut all_lessons: Vec<LessonWithTrees> = Vec::new();

    for row in all_lesson_metadata {
        if session.is_none() && !row.published {
            continue;
        }

        let lesson_metadata = LessonMetaData {
            id: row.id,
            name: row.name,
            order_number: row.order_number,
            description: row.description,
            published: row.published,
            created_at: row.created_at,
        };

        let filter = TreeFilters {
            show_own_private: true,
            lesson_id: Some(lesson_metadata.id),
            ..Default::default()
        };

        let lesson_trees = get_queried_list(&mut *db, &page, &filter, session)
            .await
            .unwrap_or(Vec::new());

        all_lessons.push(LessonWithTrees {
            metadata: lesson_metadata,
            trees: lesson_trees,
        });
    }
    Ok(all_lessons)
}

/// Retrieve all classrooms which have a certain tree in one of its lessons.
///
/// # Arguments
/// `db` - Either a [`&PgPool`](sqlx::PgPool) or a [`&mut PgConnection`](PgConnection).
///
/// `tree_id` - The id of the tree.
///
/// # Returns
/// A [`Vec<i32>`] containing the id's of all classrooms which contain the tree.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn get_classrooms_with_tree(
    db: impl PgExecutor<'_>,
    tree_id: i32,
) -> Result<Vec<i32>, ApiError> {
    let classrooms = query!(
        "SELECT id FROM classrooms WHERE EXISTS
            (SELECT * FROM lessons LEFT JOIN lesson_trees ON lessons.id = lesson_trees.lesson_id
             WHERE classroom_id = classrooms.id AND tree_id = $1)",
        tree_id
    )
    .fetch_all(db)
    .await?
    .iter()
    .map(|r| r.id)
    .collect();

    Ok(classrooms)
}

/// Check whether a classroom contains a tree.
///
/// # Arguments
/// `db` - A connection to the database.
///
/// `classroom_id` - The id of the classroom to check.
///
/// `tree_id` - The id of the tree to check.
///
/// # Returns
/// A boolean value indicating whether the tree is contained by the classroom.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn check_tree_in_classroom(
    db: impl PgExecutor<'_>,
    classroom_id: &i32,
    tree_id: &i32,
) -> Result<bool, ApiError> {
    let in_classroom = query!(
        "SELECT EXISTS (
            SELECT 1 FROM lessons
            WHERE
                classroom_id = $1 AND
                EXISTS (
                    SELECT 1 FROM lesson_trees
                    WHERE
                        lesson_id = lessons.id AND
                        tree_id = $2
                    )
            )",
        classroom_id,
        tree_id,
    )
    .fetch_one(db)
    .await
    .map(|r| r.exists.unwrap())?;

    Ok(in_classroom)
}

/// Create or update a usage session for a tree in any number of classrooms.
///
/// # Arguments
/// `db` - A connection to the database.
///
/// `tree_id` - The tree that has been opened.
///
/// `classroom_sessions` - The classroom sessions of the user, which contain the given tree.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn create_classroom_usage_sessions(
    db: impl PgExecutor<'_>,
    tree_id: &i32,
    classroom_sessions: Vec<ClassroomSession>,
) -> Result<(), ApiError> {
    if classroom_sessions.is_empty() {
        return Ok(());
    }

    let classroom_ids: Vec<i32> = classroom_sessions.iter().map(|cs| cs.id).collect();
    let classroom_user_ids: Vec<i32> = classroom_sessions.iter().map(|cs| cs.num).collect();

    query!(
        "
        INSERT INTO classroom_tree_usage_sessions AS t
            (classroom_id, classroom_user_id, tree_id)
        SELECT u.classroom_id,
               u.classroom_user_id,
               $1
        FROM UNNEST($2::int[], $3::int[])
            AS u(classroom_id, classroom_user_id)
        ON CONFLICT (classroom_id, classroom_user_id, tree_id)
            DO UPDATE SET times_opened = t.times_opened + 1
        ",
        tree_id,
        &classroom_ids,
        &classroom_user_ids,
    )
    .execute(db)
    .await?;

    Ok(())
}

/// Retrieve tree usage statistics by student as a CSV file.
///
/// # Arguments
/// `db` - A [`PgConnection`] to the database.
///
/// `classroom_id` - The id of the classroom to retrieve for.
///
/// `tree_id` - The id of the tree to retrieve for.
///
/// # Returns
/// A temporary CSV-file with `times_opened` and `first_opened_at` for each `student_id`.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) or
/// a [`TempfileWriteException`](ApiError::TempfileWriteException) instead.
pub async fn retrieve_classroom_usage_sessions_by_tree(
    db: &mut PgConnection,
    classroom_id: i32,
    tree_id: &i32,
) -> Result<NamedTempFile, ApiError> {
    let sql = format!(
        "
        COPY (
            SELECT
                u.id_within_classroom AS student_id,
                COALESCE(s.times_opened, 0) AS times_opened,
                s.first_opened_at
            FROM classroom_users u
            LEFT JOIN classroom_tree_usage_sessions s
                ON u.id_within_classroom = s.classroom_user_id
                AND u.classroom_id = s.classroom_id
                AND tree_id = {tree_id}
            WHERE u.classroom_id = {classroom_id}
            ORDER BY classroom_user_id
        )
        TO STDOUT WITH (FORMAT CSV, HEADER TRUE)
        "
    );

    let mut stream = db.copy_out_raw(&sql).await?;

    let mut file = NamedTempFile::new().map_err(|_| ApiError::TempfileWriteException)?;

    while let Some(chunk) = stream.try_next().await? {
        file.write_all(&chunk)
            .map_err(|_| ApiError::TempfileWriteException)?;
    }

    Ok(file)
}

/// Record that a user opened a card, for classroom statistics.
///
/// # Arguments
/// `db` - A connection to the database.
///
/// `card_id` - Card being opened.
///
/// `timestamp` - Time at which the card was opened.
///
/// `classroom_sessions` - The classroom sessions of the user, which contain the tree containing the
/// given card.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) instead.
pub async fn log_card_opened(
    db: impl PgExecutor<'_>,
    card_id: &i32,
    timestamp: &DateTime<Utc>,
    classroom_sessions: Vec<ClassroomSession>,
) -> Result<(), ApiError> {
    if classroom_sessions.is_empty() {
        return Ok(());
    }

    let classroom_ids: Vec<i32> = classroom_sessions.iter().map(|cs| cs.id).collect();
    let classroom_user_ids: Vec<i32> = classroom_sessions.iter().map(|cs| cs.num).collect();

    query!(
        "
        INSERT INTO classroom_cards_usages
            (classroom_id, classroom_user_id, card_id, first_opened_at)
        SELECT u.classroom_id,
               u.classroom_user_id,
               $1,
               $2
        FROM UNNEST($3::int[], $4::int[])
            AS u(classroom_id, classroom_user_id)
        ON CONFLICT (classroom_id, classroom_user_id, card_id)
            DO NOTHING
        ",
        card_id,
        timestamp,
        &classroom_ids,
        &classroom_user_ids,
    )
    .execute(db)
    .await?;

    Ok(())
}

/// Retrieve card usage statistics by student as a CSV file, for a specific tree.
///
/// # Arguments
/// `db` - A [`PgConnection`] to the database.
///
/// `classroom_id` - The id of the classroom to retrieve for.
///
/// `tree_id` - The id of the tree to retrieve for.
///
/// # Returns
/// A temporary CSV-file with `time_elapsed` for each combination of `student_id` and `card_id`.
///
/// # Errors
/// May return a [`DatabaseException`](ApiError::DatabaseException) or
/// a [`TempfileWriteException`](ApiError::TempfileWriteException) instead.
pub async fn retrieve_classroom_card_usage_by_tree(
    db: &mut PgConnection,
    classroom_id: i32,
    tree_id: &i32,
) -> Result<NamedTempFile, ApiError> {
    let sql = format!(
        "
        COPY (
            SELECT
                u.id_within_classroom AS student_id,
                cards.id AS card_id,
                EXTRACT ( EPOCH FROM (c.first_opened_at - t.first_opened_at)) AS seconds_elapsed
            FROM cards
            CROSS JOIN classroom_users u
            LEFT JOIN classroom_cards_usages c
                ON c.card_id = cards.id
                AND c.classroom_user_id = u.id_within_classroom
                AND c.classroom_id = u.classroom_id
            LEFT JOIN classroom_tree_usage_sessions t
                ON t.tree_id = cards.tree_id
                AND t.classroom_user_id = u.id_within_classroom
                AND t.classroom_id = u.classroom_id
            WHERE u.classroom_id = {classroom_id}
              AND cards.tree_id = {tree_id}
            ORDER BY (u.id_within_classroom, cards.id)
        )
        TO STDOUT WITH (FORMAT CSV, HEADER TRUE)
        "
    );

    let mut stream = db.copy_out_raw(&sql).await?;

    let mut file = NamedTempFile::new().map_err(|_| ApiError::TempfileWriteException)?;

    while let Some(chunk) = stream.try_next().await? {
        file.write_all(&chunk)
            .map_err(|_| ApiError::TempfileWriteException)?;
    }

    Ok(file)
}

#[cfg(test)]
mod tests {
    use crate::db::cards::add_card;
    use crate::db::classrooms::{
        add_classroom, add_existing_tree_to_lesson, add_lesson, add_new_user_to_classroom,
        create_classroom_usage_sessions, generate_random_code, get_all_classrooms_from_ids,
        get_all_classrooms_from_owner_id, get_classroom_count_from_ids,
        get_classroom_count_from_owner_id, get_classroom_join_code_from_id,
        get_classroom_owner_from_id, get_classrooms_with_tree,
        get_lessons_with_tree_ids_from_classroom, get_name_by_number, log_card_opened,
        validate_join_code,
    };
    use crate::db::test::{initialize_classroom, initialize_db, initialize_lesson};
    use crate::get_connection_unwrap;
    use crate::structs::cards::CardData;
    use crate::structs::classrooms::{ClassroomAddData, LessonAddData};
    use crate::structs::pagination::PaginationOptions;
    use crate::structs::session::ClassroomSession;
    use chrono::{TimeZone, Utc};
    use sqlx::{PgPool, query};

    #[sqlx::test]
    async fn test_add_classroom(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;

        let classroom_add_data = ClassroomAddData {
            name: "Classroom".to_owned(),
            description: "This is a test classroom".to_owned(),
        };

        let join_code = generate_random_code(get_connection_unwrap!(db))
            .await
            .unwrap();

        let id = add_classroom(&db, &classroom_add_data, session.user_id, &join_code)
            .await
            .unwrap();

        let found_classroom_data = query!("SELECT * FROM classrooms WHERE id = $1", id)
            .fetch_one(&db)
            .await
            .unwrap();

        let found_classroom_add_data = ClassroomAddData {
            name: found_classroom_data.name,
            description: found_classroom_data.description,
        };

        assert_eq!(found_classroom_add_data, classroom_add_data);
        assert_eq!(found_classroom_data.join_code, join_code);
    }

    #[sqlx::test]
    async fn test_validate_join_code(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;

        let join_code = "TESTIN";

        assert!(validate_join_code(&db, join_code).await.unwrap().is_none());

        let classroom_add_data = ClassroomAddData {
            name: "Classroom".to_owned(),
            description: "This is a test classroom".to_owned(),
        };

        let id = add_classroom(&db, &classroom_add_data, session.user_id, join_code)
            .await
            .unwrap();

        let retrieved_id = validate_join_code(&db, join_code).await;

        assert!(retrieved_id.is_ok());
        assert_eq!(retrieved_id.unwrap(), Some(id));
    }

    #[sqlx::test]
    async fn test_add_new_user_to_classroom(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;

        let classroom_add_data = ClassroomAddData {
            name: "Classroom".to_owned(),
            description: "This is a test classroom".to_owned(),
        };

        let join_code = generate_random_code(get_connection_unwrap!(db))
            .await
            .unwrap();

        let id = add_classroom(&db, &classroom_add_data, session.user_id, &join_code)
            .await
            .unwrap();

        let name = "Gelicenseerd radiozendamateur".to_owned();

        let user_num = add_new_user_to_classroom(get_connection_unwrap!(db), id, &name).await;

        assert!(user_num.is_ok());

        let found_user_name = get_name_by_number(&db, id, user_num.unwrap())
            .await
            .unwrap();

        assert_eq!(found_user_name, Some(name));
    }

    #[sqlx::test]
    async fn test_get_all_classrooms_from_owner_id(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;

        let classroom_add_data = ClassroomAddData {
            name: "Classroom".to_owned(),
            description: "This is a test classroom".to_owned(),
        };

        let join_code = generate_random_code(get_connection_unwrap!(db))
            .await
            .unwrap();

        let classroom_id = add_classroom(&db, &classroom_add_data, session.user_id, &join_code)
            .await
            .unwrap();

        let pagination_options = PaginationOptions::new(1, 5, 1000, 500).unwrap();

        let classrooms =
            get_all_classrooms_from_owner_id(&db, session.user_id, &pagination_options)
                .await
                .unwrap();
        let found_join_code = get_classroom_join_code_from_id(&db, classrooms[0].id)
            .await
            .unwrap();

        assert_eq!(classroom_id, classrooms[0].id);
        assert_eq!(join_code, found_join_code);
        assert_eq!(classroom_add_data.name, classrooms[0].name);
        assert_eq!(classroom_add_data.description, classrooms[0].description);
        assert_eq!(session.user_id, classrooms[0].owner_id);
    }

    #[sqlx::test]
    async fn test_get_classroom_count_from_owner_id(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;
        assert_eq!(
            get_classroom_count_from_owner_id(&db, session.user_id)
                .await
                .unwrap(),
            0
        );

        initialize_classroom(get_connection_unwrap!(db), session.user_id).await;

        assert_eq!(
            get_classroom_count_from_owner_id(&db, session.user_id)
                .await
                .unwrap(),
            1
        );
    }

    #[sqlx::test]
    async fn test_get_all_classrooms_from_ids(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;

        let classroom_add_data = ClassroomAddData {
            name: "Classroom".to_owned(),
            description: "This is a test classroom".to_owned(),
        };

        let join_code = generate_random_code(get_connection_unwrap!(db))
            .await
            .unwrap();

        let classroom_id = add_classroom(&db, &classroom_add_data, session.user_id, &join_code)
            .await
            .unwrap();

        let pagination_options = PaginationOptions::new(1, 5, 1000, 500).unwrap();

        let classrooms = get_all_classrooms_from_ids(&db, &vec![classroom_id], &pagination_options)
            .await
            .unwrap();
        let found_join_code = get_classroom_join_code_from_id(&db, classrooms[0].id)
            .await
            .unwrap();

        assert_eq!(classroom_id, classrooms[0].id);
        assert_eq!(join_code, found_join_code);
        assert_eq!(classroom_add_data.name, classrooms[0].name);
        assert_eq!(classroom_add_data.description, classrooms[0].description);
        assert_eq!(session.user_id, classrooms[0].owner_id);
    }

    #[sqlx::test]
    async fn test_get_classroom_count_from_ids(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;
        assert_eq!(
            get_classroom_count_from_owner_id(&db, session.user_id)
                .await
                .unwrap(),
            0
        );

        let id1 = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let id2 = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let id3 = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;

        assert_eq!(
            get_classroom_count_from_ids(&db, &vec![id1, id2, id3])
                .await
                .unwrap(),
            3
        );
    }

    #[sqlx::test]
    async fn test_get_classroom_owner(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;
        let classroom_id = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;

        let found_owner_id = get_classroom_owner_from_id(&db, classroom_id)
            .await
            .unwrap();
        assert_eq!(found_owner_id, session.user_id);
    }

    #[sqlx::test]
    async fn test_add_lesson(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;
        let classroom_id = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;

        let lesson_add_data = LessonAddData {
            name: "Lesson".to_string(),
            description: "My very first lesson".to_string(),
            published: false,
        };

        let id1 = add_lesson(get_connection_unwrap!(db), &lesson_add_data, classroom_id)
            .await
            .unwrap();
        let id2 = add_lesson(get_connection_unwrap!(db), &lesson_add_data, classroom_id)
            .await
            .unwrap();
        let found_lesson_data1 = query!("SELECT * FROM lessons WHERE id = $1", id1)
            .fetch_one(&db)
            .await
            .unwrap();
        let found_lesson_data2 = query!("SELECT  * FROM lessons WHERE id = $1", id2)
            .fetch_one(&db)
            .await
            .unwrap();

        let found_lesson_add_data = LessonAddData {
            name: found_lesson_data1.name,
            description: found_lesson_data1.description,
            published: found_lesson_data1.published,
        };

        assert_eq!(found_lesson_add_data, lesson_add_data);
        assert_eq!(
            found_lesson_data1.order_number + 1,
            found_lesson_data2.order_number
        );
    }

    #[sqlx::test]
    async fn test_add_existing_tree_to_lesson(db: PgPool) {
        let (session, tree_id) = initialize_db(get_connection_unwrap!(db)).await;
        let classroom_id = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let found_tree_id_in_lesson = query!(
            "SELECT tree_id FROM lesson_trees WHERE lesson_id = $1",
            lesson_id,
        )
        .fetch_one(&db)
        .await
        .unwrap()
        .tree_id;

        assert_eq!(found_tree_id_in_lesson, tree_id);
    }

    #[sqlx::test]
    async fn test_get_lessons_without_tree_ids_from_classroom_teacher(db: PgPool) {
        let (session, _) = initialize_db(get_connection_unwrap!(db)).await;
        let classroom_id = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_id).await;

        let lesson = get_lessons_with_tree_ids_from_classroom(
            get_connection_unwrap!(db),
            classroom_id,
            Some(&session),
        )
        .await
        .unwrap();

        assert_eq!(lesson.len(), 1);
        assert_eq!(lesson[0].metadata.id, lesson_id);
        assert_eq!(lesson[0].trees.len(), 0);
    }

    #[sqlx::test]
    async fn test_get_lessons_with_tree_ids_from_classroom_teacher(db: PgPool) {
        let (session, tree_id) = initialize_db(get_connection_unwrap!(db)).await;
        let classroom_id = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let lesson = get_lessons_with_tree_ids_from_classroom(
            get_connection_unwrap!(db),
            classroom_id,
            Some(&session),
        )
        .await
        .unwrap();

        assert_eq!(lesson.len(), 1);
        assert_eq!(lesson[0].metadata.id, lesson_id);
        assert_eq!(lesson[0].trees.len(), 1);
        assert_eq!(lesson[0].trees[0].gen_data.id, tree_id);
    }

    #[sqlx::test]
    async fn test_get_lessons_with_tree_ids_from_classroom_student(db: PgPool) {
        let (session, tree_id) = initialize_db(get_connection_unwrap!(db)).await;
        let classroom_id = initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let lesson = get_lessons_with_tree_ids_from_classroom(
            get_connection_unwrap!(db),
            classroom_id,
            None,
        )
        .await
        .unwrap();

        assert_eq!(lesson.len(), 0);
    }

    #[sqlx::test]
    async fn test_get_classrooms_with_tree(db: PgPool) {
        let (session, tree_id) = initialize_db(get_connection_unwrap!(db)).await;
        let _classroom_without_tree_id =
            initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let classroom_with_tree_id =
            initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_with_tree_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let classroom_ids = get_classrooms_with_tree(&db, tree_id).await.unwrap();

        assert_eq!(classroom_ids, vec![classroom_with_tree_id]);
    }

    #[sqlx::test]
    async fn test_create_classroom_usage_sessions(db: PgPool) {
        let (session, tree_id) = initialize_db(get_connection_unwrap!(db)).await;
        let classroom_1_id =
            initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_1_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let classroom_1_num =
            add_new_user_to_classroom(get_connection_unwrap!(db), classroom_1_id, "Test")
                .await
                .unwrap();

        let classroom_2_id =
            initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_2_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let classroom_2_num =
            add_new_user_to_classroom(get_connection_unwrap!(db), classroom_2_id, "Test")
                .await
                .unwrap();

        let classroom_sessions = vec![
            ClassroomSession {
                id: classroom_1_id,
                num: classroom_1_num,
                name: "Test".to_owned(),
            },
            ClassroomSession {
                id: classroom_2_id,
                num: classroom_2_num,
                name: "Test".to_owned(),
            },
        ];

        create_classroom_usage_sessions(&db, &tree_id, classroom_sessions.clone())
            .await
            .unwrap();

        let result = query!(
            "SELECT * FROM classroom_tree_usage_sessions
                WHERE tree_id = $1",
            tree_id,
        )
        .fetch_all(&db)
        .await
        .unwrap();

        assert_eq!(result.len(), classroom_sessions.len());
    }

    #[sqlx::test]
    async fn test_log_card_opened(db: PgPool) {
        let (session, tree_id) = initialize_db(get_connection_unwrap!(db)).await;
        let card_id = add_card(
            &db,
            tree_id,
            &CardData {
                front: "front".to_owned(),
                back: "back".to_owned(),
            },
        )
        .await
        .unwrap();
        let classroom_1_id =
            initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_1_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let classroom_1_num =
            add_new_user_to_classroom(get_connection_unwrap!(db), classroom_1_id, "Test")
                .await
                .unwrap();

        let classroom_2_id =
            initialize_classroom(get_connection_unwrap!(db), session.user_id).await;
        let lesson_id = initialize_lesson(get_connection_unwrap!(db), classroom_2_id).await;

        add_existing_tree_to_lesson(get_connection_unwrap!(db), lesson_id, tree_id)
            .await
            .unwrap();

        let classroom_2_num =
            add_new_user_to_classroom(get_connection_unwrap!(db), classroom_2_id, "Test")
                .await
                .unwrap();

        let classroom_sessions = vec![
            ClassroomSession {
                id: classroom_1_id,
                num: classroom_1_num,
                name: "Test".to_owned(),
            },
            ClassroomSession {
                id: classroom_2_id,
                num: classroom_2_num,
                name: "Test".to_owned(),
            },
        ];

        let timestamp = Utc.timestamp_nanos(1_000_000_000_000_000);

        log_card_opened(&db, &card_id, &timestamp, classroom_sessions.clone())
            .await
            .unwrap();

        let open_times = query!(
            "SELECT * FROM classroom_cards_usages
                WHERE card_id = $1",
            card_id,
        )
        .fetch_all(&db)
        .await
        .unwrap()
        .into_iter()
        .map(|r| r.first_opened_at)
        .collect::<Vec<_>>();

        assert_eq!(
            open_times,
            classroom_sessions
                .iter()
                .map(|_| timestamp)
                .collect::<Vec<_>>()
        );
    }
}
