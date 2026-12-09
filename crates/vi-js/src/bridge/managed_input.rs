use rquickjs::{Ctx, Exception, Value};
use vi_natives::{AnimationData, GpsRequest, GpsRequestError, signature::Param};

use super::{animation, gps_request};

pub(super) enum ManagedInput {
  Animation(AnimationData),
  Gps(GpsRequest),
}

impl ManagedInput {
  pub(super) fn lay<'js>(
    ctx: &Ctx<'js>,
    kind: Param,
    name: &str,
    value: Option<&Value<'js>>,
    input: &mut Option<Box<Self>>,
  ) -> rquickjs::Result<()> {
    if input.is_some() {
      return Err(Exception::throw_message(
        ctx,
        "Multiple managed inputs in one call are unsupported",
      ));
    }
    *input = Some(Box::new(match kind {
      Param::AnimationData => Self::Animation(animation::read(ctx, name, value)?),
      Param::GpsRequest => Self::Gps(gps_request::read(ctx, name, value)?),
      _ => unreachable!("the bridge only lays managed input parameters here"),
    }));
    Ok(())
  }

  pub(super) fn with_argument<T>(
    ctx: &Ctx<'_>,
    input: Option<(usize, &Self)>,
    cells: &mut [u64],
    call: impl FnOnce(&mut [u64]) -> rquickjs::Result<T>,
  ) -> rquickjs::Result<T> {
    let Some((slot, input)) = input else {
      return call(cells);
    };
    let invoke = |cell| {
      cells[slot] = cell;
      call(cells)
    };
    match input {
      Self::Animation(data) => vi_natives::with_animation_data(data, |object| invoke(object.as_cell()))
        .ok_or_else(|| Exception::throw_message(ctx, "AnimationData is unavailable on this script thread"))?,
      Self::Gps(request) => {
        vi_natives::with_gps_request(request, |reference| invoke(reference.as_cell())).map_err(|error| match error {
          GpsRequestError::Unavailable | GpsRequestError::RecordingUnavailable(_) => {
            Exception::throw_message(ctx, &error.to_string())
          }
          _ => Exception::throw_type(ctx, &error.to_string()),
        })?
      }
    }
  }
}
