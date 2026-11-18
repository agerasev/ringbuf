use crate::rb::RbHandle;

/// Endpoint that contains a stable handle to its backing ring buffer.
///
/// # Safety
/// The handle and RB returned by all methods must remain the same. The endpoint
/// must own every role exposed by its raw producer/consumer implementations while
/// active. After close it must prevent data access through the released roles.
pub unsafe trait Endpoint {
    /// Ring buffer reference type.
    type Handle: RbHandle;

    /// Underlying ring buffer.
    fn rb(&self) -> &<Self::Handle as RbHandle>::Rb {
        self.rb_handle().rb()
    }
    /// Underlying ring buffer reference.
    fn rb_handle(&self) -> &Self::Handle;
    /// Compatibility name for the backing handle.
    fn rb_ref(&self) -> &Self::Handle {
        self.rb_handle()
    }
    /// Compatibility name for extracting the backing handle.
    fn into_rb_ref(self) -> Self::Handle
    where
        Self: Sized,
    {
        self.into_rb_handle()
    }
    /// Destructure into underlying ring buffer reference.
    fn into_rb_handle(self) -> Self::Handle;
}

unsafe impl<E: Endpoint> Endpoint for &mut E
where
    E::Handle: Clone,
{
    type Handle = E::Handle;
    fn rb_handle(&self) -> &Self::Handle {
        (**self).rb_handle()
    }
    fn into_rb_handle(self) -> Self::Handle {
        self.rb_handle().clone()
    }
}
