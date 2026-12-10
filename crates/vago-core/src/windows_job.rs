//! A Windows child starts suspended. The job owns all descendants before the child can run.
use process_wrap::std::{ChildWrapper, CommandWrap, CreationFlags, JobObject, KillOnDrop};
use std::io;
use std::process::{Child, Command};

pub struct Job(Box<dyn ChildWrapper>);

impl Job {
    pub fn spawn(command: Command) -> io::Result<Self> {
        CommandWrap::from(command)
            .wrap(CreationFlags(0x0800_0000)) // CREATE_NO_WINDOW
            .wrap(JobObject)
            .wrap(KillOnDrop)
            .spawn()
            .map(Self)
    }

    pub fn leader(&mut self) -> &mut Child {
        // SAFETY: callers only poll or stop the leader and take its pipes. The child
        // stays in its job and the wrapper retains ownership until teardown.
        unsafe { self.0.try_inner_child_mut() }.expect("JobObject wraps a native child")
    }
}
