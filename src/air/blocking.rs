use prism::{Context, air::{Name, Instance}};

pub use chk::profile::{Block, BlockAction};

pub trait BlockRuntime: Sized {
    fn create(ctx: &mut Context, name: Name) -> Instance<Block>;
    fn did_i_block(ctx: &mut Context, name: Name) -> bool;
    fn am_i_blocked(ctx: &mut Context, name: Name) -> bool;
}
impl BlockRuntime for Block {
    fn create(ctx: &mut Context, name: Name) -> Instance<Block> {
        Block::open(&ctx.air, name)
    }
    fn did_i_block(ctx: &mut Context, name: Name) -> bool {
        Block::blocked(&ctx.air, ctx.air.me(), name)
    }
    fn am_i_blocked(ctx: &mut Context, name: Name) -> bool {
        Block::blocked(&ctx.air, name, ctx.air.me())
    }
}
